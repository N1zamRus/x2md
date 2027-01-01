"""Text and image alignment helpers for the experimental PPTX hybrid."""
from html.parser import HTMLParser
import posixpath
import unicodedata
from zipfile import ZipFile
from xml.etree import ElementTree as ET
from markdown_it import MarkdownIt

MD=MarkdownIt('commonmark',{'html':True}).enable('table')

class Text(HTMLParser):
    def __init__(self):
        super().__init__(convert_charrefs=True);self.parts=[];self.ignored=0
    def handle_starttag(self,tag,attrs):
        if tag in ('script','style'):self.ignored+=1
        if tag in ('p','li','tr','td','th','h1','h2','h3','h4','br','blockquote'):self.parts.append(' ')
    def handle_endtag(self,tag):
        if tag in ('script','style'):self.ignored-=1
        if tag in ('p','li','tr','td','th','h1','h2','h3','h4','blockquote'):self.parts.append(' ')
    def handle_data(self,data):
        if not self.ignored:self.parts.append(data)

def visible(markdown):
    parser=Text();parser.feed(MD.render(markdown))
    return ' '.join(unicodedata.normalize('NFC',''.join(parser.parts)).split())

def source_image_name(source,page,shape_id,expected_part):
    """Resolve PPTX shape relationship without guessing which image it names."""
    ns={'p':'http://schemas.openxmlformats.org/presentationml/2006/main',
        'a':'http://schemas.openxmlformats.org/drawingml/2006/main',
        'r':'http://schemas.openxmlformats.org/officeDocument/2006/relationships',
        'rel':'http://schemas.openxmlformats.org/package/2006/relationships'}
    with ZipFile(source) as z:
        slide=ET.fromstring(z.read(f'ppt/slides/slide{page}.xml'))
        rel=ET.fromstring(z.read(f'ppt/slides/_rels/slide{page}.xml.rels'))
        targets={x.attrib['Id']:x.attrib.get('Target','') for x in rel.findall('rel:Relationship',ns)}
        matches=[]
        for pic in slide.findall('.//p:pic',ns):
            prop=pic.find('p:nvPicPr/p:cNvPr',ns);blip=pic.find('.//a:blip',ns)
            if prop is None or blip is None or prop.attrib.get('id')!=shape_id:continue
            rid=blip.attrib.get('{%s}embed'%ns['r']);dest=targets.get(rid,'')
            part=posixpath.normpath(posixpath.join('ppt/slides',dest))
            if part==expected_part:matches.append(prop.attrib.get('descr',''))
        return matches[0] if len(matches)==1 else ''
