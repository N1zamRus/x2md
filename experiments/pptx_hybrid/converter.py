"""Fail-closed PPTX research prototype: x2md text + PPTX2Markdown structure.

Not integrated into the public x2md API. Supports a deliberately narrow set of
plain text, image, list and table cases and fails on ambiguity. Formula text
must be supplied by x2md and match the limited supported expression grammar.
"""
from collections import Counter
from pathlib import Path
from html import unescape
from tempfile import TemporaryDirectory
from zipfile import ZipFile
from xml.etree import ElementTree as ET
import hashlib
import importlib.metadata
import json
import re
import shutil
import sys
import pptx2markdown
import x2md
import x2md._native
from .alignment import MD, source_image_name, visible
from .math_normalize import canonical_simple_math

class Unsupported(ValueError):pass
MAX_IMAGE_BYTES=32*1024*1024
MAX_TOTAL_IMAGE_BYTES=128*1024*1024

def sha256_file(path):
    digest=hashlib.sha256()
    with Path(path).open('rb') as stream:
        for chunk in iter(lambda:stream.read(1024*1024),b''):digest.update(chunk)
    return digest.hexdigest()

def check_base_formula(text,latex):
    expected=canonical_simple_math(latex)
    if expected is None:raise Unsupported('Formula equivalence requires separate handling')
    expressions=re.findall(r'(?<!\\)\$(?!\$)(.*?)(?<!\\)\$',text,flags=re.DOTALL)
    matches=[expr for expr in expressions if canonical_simple_math(expr)==expected]
    if len(matches)!=1:raise Unsupported('Formula could not be matched uniquely to x2md output')

def replace_one(text,pattern,replacement,reason):
    found=list(re.finditer(pattern,text,re.MULTILINE))
    if len(found)!=1:raise Unsupported(f'{reason}: expected one match, got {len(found)}')
    match=found[0]
    if callable(replacement):replacement=replacement(match)
    return text[:match.start()]+replacement+text[match.end():]

def line_pattern(value):
    if any(ch in value for ch in '\n\r'):raise Unsupported('Multiline text cannot be safely aligned')
    return r'(?m)^('+re.escape(value)+r')[ \t]*$'

def find_toc_links(source):
    ns={'p':'http://schemas.openxmlformats.org/presentationml/2006/main',
        'a':'http://schemas.openxmlformats.org/drawingml/2006/main',
        'r':'http://schemas.openxmlformats.org/officeDocument/2006/relationships',
        'rel':'http://schemas.openxmlformats.org/package/2006/relationships'}
    found={}
    with ZipFile(source) as z:
        names=[name for name in z.namelist() if re.fullmatch(r'ppt/slides/slide[1-9][0-9]*\.xml',name)]
        for name in names:
            page=int(re.search(r'slide([0-9]+)\.xml$',name).group(1))
            slide=ET.fromstring(z.read(name));all_links=slide.findall('.//a:hlinkClick',ns)
            if not all_links:continue
            rel_name=f'ppt/slides/_rels/slide{page}.xml.rels'
            rel=ET.fromstring(z.read(rel_name))
            targets={r.attrib['Id']:(r.attrib.get('Target',''),r.attrib.get('TargetMode','')) for r in rel.findall('rel:Relationship',ns)}
            handled=0;found[page]=[]
            for shape in slide.findall('.//p:sp',ns):
                links=shape.findall('.//a:hlinkClick',ns)
                if not links:continue
                destinations={targets.get(link.attrib.get('{%s}id'%ns['r']),('', '')) for link in links}
                if len(destinations)!=1:raise Unsupported('Distinct links within one slide shape need separate alignment')
                dest,mode=destinations.pop()
                match=re.fullmatch(r'(?:\.\./slides/)?slide([1-9][0-9]*)\.xml',dest)
                if match:kind,value='slide',int(match.group(1))
                elif mode=='External' and dest:kind,value='external',dest
                else:raise Unsupported('Unsupported link relationship')
                label=''.join(x.text or '' for x in shape.findall('.//a:t',ns))
                if not label or any(c in label for c in '[]\n\r'):
                    raise Unsupported('Unsupported link text')
                found[page].append((label,kind,value));handled+=len(links)
            if handled!=len(all_links):raise Unsupported('Unsupported link outside a text shape')
    return found

def apply_list(text,block):
    current=block.start-1;subcounts={}
    indentation='  ' if not block.ordered and all(item.ordered in (None,False) for item in block.items) else '    '
    for item in block.items:
        value=visible(item.text)
        if not value or any(c in value for c in '\n\r'):raise Unsupported('Complex list text')
        level=item.level
        if level>3:raise Unsupported('Deep list not implemented')
        ordered=block.ordered if item.ordered is None else item.ordered
        if level==0:
            if ordered:current+=1;number=current
            subcounts.clear()
        elif ordered:subcounts[level]=subcounts.get(level,0)+1;number=subcounts[level]
        marker=str(number)+'.' if ordered else '-'
        pattern=r'(?m)^[ \t]*(?:[0-9]+\.|[-+*])[ \t]+('+re.escape(value)+r')[ \t]*$'
        text=replace_one(text,pattern,lambda match:indentation*level+marker+' '+match.group(1),'list item '+value)
    return text

TABLE=re.compile(r'(?m)^\|[^\n]*\|[ \t]*\n(?:^\|[^\n]*\|[ \t]*\n)+')
def apply_table(text,block):
    expected=block.rows
    if not expected:raise Unsupported('Table lacks cell data')
    candidates=[]
    for match in TABLE.finditer(text):
        lines=match.group().strip().splitlines()
        if len(lines)<2:continue
        raw_rows=[line.strip()[1:-1] for line in (lines[:1]+lines[2:])]
        if any('\\\\' in row for row in raw_rows):raise Unsupported('Ambiguous escaped table delimiter')
        rows=[[v.strip() for v in re.split(r'(?<!\\)\|',row)] for row in raw_rows]
        if len(rows)!=len(expected) or any(len(row)!=len(erow) for row,erow in zip(rows,expected)):continue
        if all((cell.merged_from is not None and not visible(value)) or
               (cell.merged_from is None and visible(cell.text)==visible(value))
               for row,erow in zip(rows,expected) for value,cell in zip(row,erow)):
            candidates.append((match,rows))
    if len(candidates)!=1:raise Unsupported(f'Table alignment yielded {len(candidates)} candidates')
    match,rows=candidates[0];html=['<table>']
    # Keep x2md's original Markdown when no merged cells need HTML spans.
    if not any(cell.row_span>1 or cell.col_span>1 for row in expected for cell in row):
        return text
    if block.caption_rows:raise Unsupported('Caption rows need separate alignment')
    for row_index,(row,erow) in enumerate(zip(rows,expected)):
        html.append('<tr>')
        for value,cell in zip(row,erow):
            if cell.merged_from is not None:continue
            attributes=(f' rowspan="{cell.row_span}"' if cell.row_span>1 else '')+(f' colspan="{cell.col_span}"' if cell.col_span>1 else '')
            tag='th' if row_index<block.header_rows else 'td'
            html.append('<'+tag+attributes+'>'+MD.renderInline(value)+'</'+tag+'>')
        html.append('</tr>')
    html.append('</table>')
    return text[:match.start()]+''.join(html)+'\n'+text[match.end():]

def apply_emphasis(text,block):
    # Only plain complete paragraphs with simple bold/italic are supported.
    for line in block.text.splitlines():
        matched=re.fullmatch(r'\*\*(.+)\*\*',line) or re.fullmatch(r'\*([^*]+)\*',line)
        if not matched:continue
        content=matched.group(1)
        if any(c in content for c in '*_[]<>\\'):raise Unsupported('Complex inline formatting')
        marker='**' if line.startswith('**') else '*'
        text=replace_one(text,line_pattern(content),lambda match:marker+match.group(1)+marker,'formatted paragraph '+content)
    return text

def reorder_text_only_slide(text,slide):
    """Use a confident library order only when each x2md paragraph maps once."""
    if slide.reading_order is not None or any(b.kind not in ('heading','text') for b in slide.blocks):
        return text,False
    blocks=list(slide.blocks)
    if not blocks:return text,False
    fragments=[x for x in re.split(r'\n{2,}',text.strip('\n')) if x.strip()]
    note_indices=[i for i,fragment in enumerate(fragments) if fragment.strip()=='### Notes']
    if slide.notes:
        if len(note_indices)!=1:return text,False
        end=note_indices[0]
    else:
        if note_indices:return text,False
        end=len(fragments)
    chosen=[]
    for block in blocks:
        wanted=visible(block.text)
        matches=[i for i,fragment in enumerate(fragments[:end]) if visible(fragment)==wanted]
        if len(matches)!=1 or matches[0] in chosen:return text,False
        chosen.append(matches[0])
    if set(chosen)!=set(range(end)) or chosen==sorted(chosen):return text,False
    return '\n\n'.join([*(fragments[i] for i in chosen),*fragments[end:]]),True

def convert(source,target):
    chunks=list(x2md.iter_markdown(str(source),x2md.FileFormat.Pptx,x2md.Ocr(x2md.OcrMode.Off)))
    base={c.page:c.markdown for c in chunks}
    links=find_toc_links(source)
    referenced={destination for page_links in links.values() for _,kind,destination in page_links if kind=='slide'}
    diagnostics=[];image_names={};result=[]
    with pptx2markdown.parse(source) as document:
        slides=document.document.slides
        if len(slides)!=len(base):raise Unsupported('Slide count mismatch')
        descriptors={a.id:a for a in document.document.assets}
        for slide in slides:
            if slide.page not in base:raise Unsupported('Slide numbering mismatch')
            text=base[slide.page];local_images=[]
            headings=[b for b in slide.blocks if b.kind=='heading']
            if len(headings)>1:raise Unsupported('Multiple headings per slide need separate alignment')
            if not headings and (slide.blocks or visible(text)):raise Unsupported('Untitled nonempty slide needs separate alignment')
            if headings:
                title=visible(headings[0].text)
                if any(c in title for c in '\n\r#'):raise Unsupported('Complex title')
                marked=r'(?m)^#{1,6}[ \t]+('+re.escape(title)+r')[ \t]*$'
                pattern=marked if re.search(marked,text) else line_pattern(title)
                # Project PPTX conventions reserve level 1 above slide titles.
                level=max(2,headings[0].level)
                text=replace_one(text,pattern,lambda match:'#'*level+' '+match.group(1),'slide heading')
            for block in slide.blocks:
                if block.kind=='list':text=apply_list(text,block)
                elif block.kind=='table':text=apply_table(text,block)
                elif block.kind=='text':text=apply_emphasis(text,block)
                elif block.kind=='image':
                    descriptor=descriptors[block.asset_id]
                    name=source_image_name(source,slide.page,block.shape_id,descriptor.source_part)
                    if not name or any(c in name for c in '[]()\n\r'):raise Unsupported('Image description cannot be matched safely')
                    if descriptor.size>MAX_IMAGE_BYTES:raise Unsupported('Image exceeds prototype size limit')
                    data=document.assets.read_bytes(block.asset_id);digest=hashlib.sha256(data).hexdigest()
                    if len(data)!=descriptor.size or digest!=descriptor.sha256:raise Unsupported('Image payload size or hash mismatch')
                    suffix=Path(descriptor.original_name).suffix.lower()
                    if not re.fullmatch(r'\.[a-z0-9]{1,8}',suffix):raise Unsupported('Unsupported image extension')
                    filename=digest+suffix
                    if filename not in image_names and sum(map(len,image_names.values()))+len(data)>MAX_TOTAL_IMAGE_BYTES:
                        raise Unsupported('Images exceed prototype total size limit')
                    image_names[filename]=data;local_images.append(name)
                    text=replace_one(text,line_pattern(name),lambda match:f'![{match.group(1)}](assets/{filename})','image '+name)
                elif block.kind=='math':
                    check_base_formula(text,block.latex)
                    diagnostics.append({'page':slide.page,'block':block.id,'status':'formula_preserved_from_x2md'})
                elif block.kind in ('heading','chart'):pass
                else:raise Unsupported('Unsupported structural block '+block.kind)
            reordered=False
            if not links.get(slide.page):
                text,reordered=reorder_text_only_slide(text,slide)
                if reordered:diagnostics.append({'page':slide.page,'status':'text_blocks_reordered_by_structural_model'})
            for label,kind,destination in links.get(slide.page,[]):
                if kind=='slide':
                    if destination not in base:raise Unsupported('Internal link targets missing slide')
                    text=replace_one(text,line_pattern(label),lambda match:f'[{match.group(1)}](#slide{destination})','internal link '+label)
                else:
                    pattern=r'(?m)^\['+re.escape(label)+r'\]\(([^)]+)\)[ \t]*$'
                    matches=list(re.finditer(pattern,text))
                    if len(matches)!=1 or unescape(matches[0].group(1))!=destination:
                        raise Unsupported('External link was not preserved unambiguously by x2md')
            if slide.page in referenced:text=f'<a id="slide{slide.page}"></a>\n\n'+text
            comparison=base[slide.page]
            for name in local_images:
                comparison=replace_one(comparison,line_pattern(name),'','baseline image placeholder')
            # Compare visible text after removing x2md's image placeholders; the
            # placeholder survives as Markdown alt text and is not source prose.
            before,after=visible(comparison),visible(text)
            if (not reordered and before!=after) or (reordered and Counter(before.split())!=Counter(after.split())):
                raise Unsupported(f'Visible x2md text changed on slide {slide.page}')
            if re.search(r'(?mi)^[ \t]*(?:`{3,}|~{3,}|<pre\b)',text):
                raise Unsupported('Preformatted blocks need whitespace-preserving rendering')
            if text.strip():result.append(re.sub(r'\n{3,}','\n\n',text.strip('\n')))
    target.parent.mkdir(parents=True,exist_ok=True)
    with TemporaryDirectory(dir=target.parent,prefix='.stage-') as staged:
        stage=Path(staged);(stage/'assets').mkdir()
        for filename,data in image_names.items():(stage/'assets'/filename).write_bytes(data)
        (stage/'output.md').write_text('\n\n'.join(result)+'\n',encoding='utf-8')
        (stage/'diagnostics.json').write_text(json.dumps({'status':'prototype_partial',
          'input_sha256':sha256_file(source),
          'warnings':diagnostics,'source_text':'x2md','structure':'pptx2markdown and PPTX slide relationships',
          'x2md_version':importlib.metadata.version('x2md'),
          'x2md_native_path':x2md._native.__file__,
          'x2md_native_sha256':sha256_file(x2md._native.__file__),
          'pptx2markdown_version':importlib.metadata.version('pptx2markdown')},ensure_ascii=False,indent=2)+'\n')
        # Reserve a fresh output directory only after all validation succeeds;
        # never overwrite an existing destination.
        target.mkdir(exist_ok=False)
        for path in stage.iterdir():shutil.move(str(path),str(target/path.name))
    return diagnostics

def main():
    source=Path(sys.argv[1]).resolve();target=Path(sys.argv[2]).resolve()
    try:print(json.dumps(convert(source,target),ensure_ascii=False))
    except Exception as error:
        print(f'{type(error).__name__}: {error}',file=sys.stderr)
        sys.exit(1)

if __name__=='__main__':main()
