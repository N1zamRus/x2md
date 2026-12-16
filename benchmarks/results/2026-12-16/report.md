# x2md / MarkItDown benchmark

Recorded: 2026-12-16T07:57:13.721691+00:00. Python 3.13.14; Linux-7.3.8-zen1-1-zen-x86_64-with-glibc2.44.
CPU: AMD Ryzen 5 5500U with Radeon Graphics; 12 logical CPUs.
Packages: x2md 0.1.4; MarkItDown 0.1.10.

See [the methodology](../../README.md), [interactive chart](report.html) and [raw measurements](results.json).
Times are medians in milliseconds. Ratio = MarkItDown / x2md warm time; values above 1 mean x2md completed sooner. RSS includes interpreter, imports, initialization and all conversions in one worker.

| Case | Input bytes | x2md warm ms | MarkItDown warm ms | Ratio | x2md first result ms | MarkItDown first result ms | x2md RSS MiB | MarkItDown RSS MiB |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| report-small-csv | 55 | 0.026 | 5.276 | 203.743 | 57.001 | 439.794 | 28.164 | 116.121 |
| report-small-docx | 36990 | 3.608 | 193.516 | 53.634 | 69.199 | 635.396 | 30.742 | 145.277 |
| report-small-epub | 1529 | 0.090 | 8.622 | 96.311 | 60.153 | 463.166 | 29.090 | 116.648 |
| report-small-html | 549 | 0.039 | 8.096 | 208.657 | 56.044 | 471.414 | 28.164 | 116.223 |
| report-small-pdf | 1756 | 0.604 | 17.977 | 29.779 | 62.826 | 441.938 | 35.082 | 116.680 |
| report-small-pptx | 28730 | 0.161 | 23.382 | 145.290 | 60.167 | 464.532 | 28.719 | 117.070 |
| report-small-txt | 221 | 0.009 | 6.682 | 766.402 | 56.620 | 443.114 | 28.289 | 116.336 |
| report-medium-csv | 823 | 0.036 | 6.254 | 175.796 | 60.287 | 454.157 | 28.664 | 116.363 |
| report-medium-docx | 37512 | 3.706 | 300.669 | 81.125 | 60.162 | 664.347 | 31.012 | 147.176 |
| report-medium-epub | 12231 | 0.901 | 48.458 | 53.777 | 55.378 | 490.580 | 29.082 | 117.820 |
| report-medium-html | 9261 | 0.393 | 32.423 | 82.453 | 57.870 | 476.311 | 28.289 | 117.906 |
| report-medium-pdf | 18301 | 13.475 | 155.922 | 11.571 | 74.577 | 580.924 | 36.039 | 117.473 |
| report-medium-pptx | 60501 | 1.172 | 94.326 | 80.500 | 58.349 | 554.184 | 28.711 | 122.965 |
| report-medium-txt | 5549 | 0.010 | 6.727 | 665.998 | 55.820 | 562.470 | 28.664 | 116.199 |
| report-large-csv | 3223 | 0.057 | 6.616 | 115.146 | 58.057 | 448.915 | 28.664 | 116.188 |
| report-large-docx | 38871 | 4.908 | 478.664 | 97.534 | 63.407 | 955.349 | 31.879 | 145.074 |
| report-large-epub | 45531 | 3.425 | 120.521 | 35.193 | 63.626 | 572.858 | 29.215 | 118.688 |
| report-large-html | 36486 | 1.530 | 120.112 | 78.504 | 58.127 | 809.377 | 28.664 | 122.195 |
| report-large-pdf | 70319 | 59.799 | 511.913 | 8.561 | 120.318 | 1014.472 | 36.828 | 119.000 |
| report-large-pptx | 159762 | 4.343 | 276.331 | 63.629 | 59.530 | 706.297 | 28.867 | 130.770 |
| report-large-txt | 22199 | 0.019 | 7.239 | 375.449 | 60.804 | 451.966 | 28.289 | 116.191 |

## Content checks

Token recall measures retention of source word occurrences after case folding. It does not measure semantic accuracy, layout fidelity or unwanted extra text. Structure checks look for specific Markdown constructs. Inspect the saved outputs.

| Case | Engine | Token recall | Markers | Ordered | Structure probes | Output |
| --- | --- | ---: | ---: | --- | --- | --- |
| report-small-csv | x2md | 100.00% | 1/1 | True | table: pass | [Markdown](outputs/report-small-csv-x2md-0.md) |
| report-small-csv | markitdown | 100.00% | 1/1 | True | table: pass | [Markdown](outputs/report-small-csv-markitdown-0.md) |
| report-small-docx | x2md | 100.00% | 1/1 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-small-docx-x2md-2.md) |
| report-small-docx | markitdown | 100.00% | 1/1 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-small-docx-markitdown-2.md) |
| report-small-epub | x2md | 100.00% | 1/1 | True | heading: pass, table: pass | [Markdown](outputs/report-small-epub-x2md-2.md) |
| report-small-epub | markitdown | 100.00% | 1/1 | True | heading: pass, table: pass | [Markdown](outputs/report-small-epub-markitdown-1.md) |
| report-small-html | x2md | 100.00% | 1/1 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-small-html-x2md-0.md) |
| report-small-html | markitdown | 100.00% | 1/1 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-small-html-markitdown-1.md) |
| report-small-pdf | x2md | 100.00% | 1/1 | True | n/a | [Markdown](outputs/report-small-pdf-x2md-1.md) |
| report-small-pdf | markitdown | 100.00% | 1/1 | True | n/a | [Markdown](outputs/report-small-pdf-markitdown-2.md) |
| report-small-pptx | x2md | 100.00% | 1/1 | True | heading: pass, table: pass | [Markdown](outputs/report-small-pptx-x2md-2.md) |
| report-small-pptx | markitdown | 100.00% | 1/1 | True | heading: pass, table: pass | [Markdown](outputs/report-small-pptx-markitdown-2.md) |
| report-small-txt | x2md | 100.00% | 1/1 | True | n/a | [Markdown](outputs/report-small-txt-x2md-0.md) |
| report-small-txt | markitdown | 100.00% | 1/1 | True | n/a | [Markdown](outputs/report-small-txt-markitdown-2.md) |
| report-medium-csv | x2md | 100.00% | 25/25 | True | table: pass | [Markdown](outputs/report-medium-csv-x2md-0.md) |
| report-medium-csv | markitdown | 100.00% | 25/25 | True | table: pass | [Markdown](outputs/report-medium-csv-markitdown-2.md) |
| report-medium-docx | x2md | 100.00% | 25/25 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-medium-docx-x2md-1.md) |
| report-medium-docx | markitdown | 100.00% | 25/25 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-medium-docx-markitdown-1.md) |
| report-medium-epub | x2md | 100.00% | 25/25 | True | heading: pass, table: pass | [Markdown](outputs/report-medium-epub-x2md-1.md) |
| report-medium-epub | markitdown | 100.00% | 25/25 | True | heading: pass, table: pass | [Markdown](outputs/report-medium-epub-markitdown-2.md) |
| report-medium-html | x2md | 100.00% | 25/25 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-medium-html-x2md-0.md) |
| report-medium-html | markitdown | 100.00% | 25/25 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-medium-html-markitdown-0.md) |
| report-medium-pdf | x2md | 100.00% | 25/25 | True | n/a | [Markdown](outputs/report-medium-pdf-x2md-1.md) |
| report-medium-pdf | markitdown | 100.00% | 25/25 | True | n/a | [Markdown](outputs/report-medium-pdf-markitdown-0.md) |
| report-medium-pptx | x2md | 100.00% | 25/25 | True | heading: pass, table: pass | [Markdown](outputs/report-medium-pptx-x2md-1.md) |
| report-medium-pptx | markitdown | 100.00% | 25/25 | True | heading: pass, table: pass | [Markdown](outputs/report-medium-pptx-markitdown-0.md) |
| report-medium-txt | x2md | 100.00% | 25/25 | True | n/a | [Markdown](outputs/report-medium-txt-x2md-0.md) |
| report-medium-txt | markitdown | 100.00% | 25/25 | True | n/a | [Markdown](outputs/report-medium-txt-markitdown-1.md) |
| report-large-csv | x2md | 100.00% | 100/100 | True | table: pass | [Markdown](outputs/report-large-csv-x2md-0.md) |
| report-large-csv | markitdown | 100.00% | 100/100 | True | table: pass | [Markdown](outputs/report-large-csv-markitdown-2.md) |
| report-large-docx | x2md | 100.00% | 100/100 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-large-docx-x2md-0.md) |
| report-large-docx | markitdown | 100.00% | 100/100 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-large-docx-markitdown-2.md) |
| report-large-epub | x2md | 100.00% | 100/100 | True | heading: pass, table: pass | [Markdown](outputs/report-large-epub-x2md-2.md) |
| report-large-epub | markitdown | 100.00% | 100/100 | True | heading: pass, table: pass | [Markdown](outputs/report-large-epub-markitdown-1.md) |
| report-large-html | x2md | 100.00% | 100/100 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-large-html-x2md-1.md) |
| report-large-html | markitdown | 100.00% | 100/100 | True | heading: pass, table: pass, link: pass | [Markdown](outputs/report-large-html-markitdown-1.md) |
| report-large-pdf | x2md | 100.00% | 100/100 | True | n/a | [Markdown](outputs/report-large-pdf-x2md-1.md) |
| report-large-pdf | markitdown | 100.00% | 100/100 | True | n/a | [Markdown](outputs/report-large-pdf-markitdown-0.md) |
| report-large-pptx | x2md | 100.00% | 100/100 | True | heading: pass, table: pass | [Markdown](outputs/report-large-pptx-x2md-2.md) |
| report-large-pptx | markitdown | 100.00% | 100/100 | True | heading: pass, table: pass | [Markdown](outputs/report-large-pptx-markitdown-0.md) |
| report-large-txt | x2md | 100.00% | 100/100 | True | n/a | [Markdown](outputs/report-large-txt-x2md-2.md) |
| report-large-txt | markitdown | 100.00% | 100/100 | True | n/a | [Markdown](outputs/report-large-txt-markitdown-0.md) |
