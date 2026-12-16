# Desktop replays of the 2 December reader fixes

17 December 2026. Exact package: signed `dpdf-0.1.71-1.fc45` (`/usr/libexec/dpdf/dpdf`
with bundled PDFium chromium/8206), checks from the `v0.1.71` tag. The fixes
below are all ancestors of v0.1.71 and of v0.1.72.

| Fix | Earlier status | Replay | Result |
| --- | --- | --- | --- |
| [Zoomed facing-page jump](T05-facing-page-jump-2026-12-02.md) | Corrected runtime and native replay pending | `check-viewport.py` on the packaged binary in a private X11 display at scales 1, 1.5 and 2. The diagnostic includes the explicit jump in a zoomed spread with the assertion added by `e38d737` | PASS at all three scales, 12 layout cases and 12 zoom cases each |
| [Visible-page render priority](T05-visible-page-priority-2026-12-02.md) | Exact-candidate timings and native validation pending | Same `check-viewport.py` runs ("explicit page jumps queue their target render immediately"), plus real-input timing (below) | PASS |
| [Pointer zoom over blank margins](T05-wheel-zoom-margins-2026-12-02.md) | Reproduced with real X11 input on v0.1.60; the fix passed Linux and hosted Windows checks in [#76](https://github.com/w3fans/dPDF/pull/76) | Not repeated here | Previous PASS retained; Ctrl+wheel over margins is in the owner checklist |
| [Closing Find during a search](T06-find-closure-2026-12-02.md) | Replayed with real keyboard input before merge | No change since; not repeated | Previous PASS retained |

## Real-input jump timing

This reproduces the 2 December measurement method on the signed package:

- 1440 × 1000 private Xvfb display, continuous layout selected through the View
  menu, 148% default zoom.
- Two generated five-page PDFs with a colored band per page. A page with
  60,000 vector strokes sits either immediately before the target (page 2) or
  after it (page 4).
- The page entry receives the X11 key events `3` and `Return` through xdotool.
  The timer stops when the page-3 band fills the reader viewport.
- Five alternating trials per file. Source bytes were unchanged after every
  trial.

| Dense page | Median | Trials (ms) |
| --- | --- | --- |
| Adjacent, page 2 | **159 ms** | 253, 176, 153, 159, 90 |
| Distant, page 4 | **144 ms** | 84, 169, 252, 108, 144 |

On 2 December the unfixed build took 810 ms with the dense page adjacent and
75 ms with it distant. The penalty for an adjacent dense page is gone: the two
medians now differ by 15 ms, which is within capture-polling noise. Times include
key delivery, ImageMagick screen capture and polling, so they are upper bounds.

The harness and raw results are retained outside Git with the T05 corpus
measurements.
