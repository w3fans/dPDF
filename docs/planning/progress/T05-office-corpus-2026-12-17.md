# T05 real-document reader performance on Fedora 45

17 December 2026. This closes the remaining Fedora part of T05: performance on
real documents instead of generated fixtures.

## What was measured

- **Binary:** installed signed package `dpdf-0.1.71-1.fc45` (`/usr/bin/dpdf`
  SHA-256 `c051dd23…b83b0d4`) with its bundled PDFium chromium/8206 library.
- **Machine:** AMD Ryzen 7 5700G, 6 vCPUs available, Fedora 45, warm file cache.
- **Command:** `dpdf --benchmark-reader FILE`, four runs per document. The first
  run is reported separately as cold; medians use the three warm runs. Peak
  resident memory comes from `/usr/bin/time`.
- **Scope:** headless reader engine: bind, read, load, metadata, first render
  at 1000 px, page 7, last page, 2400 px zoom, a 148 px thumbnail and a cached
  revisit. Window presentation is excluded. The
  [v0.1.71 release record](../../RELEASE-STATUS.md#v0171--published-and-verified-on-11-december-2026)
  holds the GUI first-frame comparison with GNOME Papers.

## Corpus

56 documents with 1,907 pages in total, kept outside Git:

- 41 one- and two-page business documents (invoices, quotes, payment slips) in
  five languages, exported by a Skia-based renderer, plus two multi-page
  invoice bundles;
- 4 LaTeX papers and specifications (pdfTeX and xdvipdfmx);
- 9 manuals and font specimens from Fedora documentation packages, including
  314- and 327-page manuals and Arabic, Myanmar and symbol fonts;
- ISO 32000-1 (756 pages, Acrobat Distiller, large outline);
- the 120-page generated scan used for Scenario A.

## Results (median of warm runs per document; then median / 90th percentile / max across documents)

- First page ready: **22.5 / 40.9 / 97.2 ms**. The maximum is ISO 32000-1, where
  metadata and outline reading take 68.5 ms of the total.
- Page 7: 0.0 / 15.3 / 46.0 ms (0 means the document has fewer pages and the
  sample is a cache hit).
- Last page: 0.0 / 11.3 / 69.3 ms.
- 2400 px zoom render: 72.0 / 81.6 / 92.6 ms.
- Thumbnail: 3.3 / 6.1 / 12.2 ms.
- Peak resident memory: at most **132 MB** (ISO 32000-1); one-page documents use
  about 83 MB.
- Cold first runs: the median is in line with warm runs. The worst single cold run
  was 234 ms, on a file that was not yet in the page cache.
- Failures: **none**. Every document opened, rendered and reported metadata.

## Assessment

All documents stay far inside the proposed T05 guard. No document produced a
first page slower than 100 ms at engine level or used more than 132 MB. Metadata
cost grows with page count and outline size (about 0.09 ms per page on the
longest documents). This is acceptable up to several thousand pages. Very long
documents remain covered by the generated 18,000-page Find and 1,000-page cases.

Remaining for T05: the operator's Scenario A walkthrough checks perceived speed
on the acceptance machines, including Windows. No code change is needed.
