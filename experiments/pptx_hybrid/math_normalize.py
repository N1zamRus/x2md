"""Limited, syntax-tree-based comparison for simple equations."""
import ast
import re
import unicodedata

def canonical_simple_math(value):
    """Return a structural key, or None for syntax we cannot safely compare.

    This deliberately does not reorder, simplify, or discard grouping.
    """
    value=unicodedata.normalize('NFKC',value)
    value=re.sub(r'\\displaystyle\b','',value)
    value=re.sub(r'\\mathit\s*\{\s*([A-Za-z])\s*\}',r'\1',value)
    value=re.sub(r'\\text\s*\{\s*([0-9+\-*/^().=\s]+)\s*\}',r'\1',value)
    if not re.fullmatch(r'[A-Za-z0-9+\-*/^().={}\s]+',value):return None
    value=re.sub(r'\s+','',value).replace('{','(').replace('}',')').replace('^','**')
    sides=value.split('=')
    if len(sides)!=2:return None
    allowed=(ast.Expression,ast.BinOp,ast.UnaryOp,ast.Add,ast.Sub,ast.Mult,ast.Div,
             ast.Pow,ast.UAdd,ast.USub,ast.Name,ast.Load,ast.Constant)
    try:
        trees=[ast.parse(side,mode='eval') for side in sides]
    except (SyntaxError,ValueError):return None
    if any(not isinstance(node,allowed) for tree in trees for node in ast.walk(tree)):return None
    if any(isinstance(node,ast.Constant) and (not isinstance(node.value,int) or isinstance(node.value,bool))
           for tree in trees for node in ast.walk(tree)):return None
    return ' = '.join(ast.dump(tree,include_attributes=False) for tree in trees)
