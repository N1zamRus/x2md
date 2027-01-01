# Experimental PPTX hybrid

This research prototype is **not** a public x2md backend and is not ready for
production. It uses x2md's PPTX text, the structural model from
`pptx2markdown==0.3.0`, and source slide relationships. It can add a restricted
set of headings, lists, emphasis, links, merged tables and relative image links.
It rejects ambiguous alignment rather than guessing and does not overwrite an
existing output directory.

Mathematical objects must already be extracted by x2md and match a deliberately
limited expression grammar; unrecognized or ambiguous cases fail. Charts
retain x2md's original Markdown, and other unsupported cases fail. The
prototype does not satisfy the project acceptance criteria or replace the
Rust and Python public APIs.

Install the project's Python binding, plus `pptx2markdown==0.3.0` and
`markdown-it-py==4.4.0`, in an isolated environment. From the repository root:

```bash
python -m experiments.pptx_hybrid /path/to/input.pptx /path/to/new-output-directory
```

The output directory contains `output.md`, an `assets` directory, and
`diagnostics.json`. The text-preservation guard compares x2md's rendered text
per slide, excluding image descriptions that become image alt text; formulas
are checked separately. This guard is not a full reference comparison.
