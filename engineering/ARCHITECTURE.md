# Architecture boundaries

[Application architecture](../docs/ARCHITECTURE.md) describes the reader, worker, edits, recovery and platform ports. Rust and Slint own the reader. PDFium handles stay on the PDF worker and dedicated engine helpers. Paths and immutable PDF snapshots cross that boundary. qpdf edits go through the bounded helper and publish a separate output using the storage adapter. The original source remains intact.

The [executable policy](policy.json) records existing paths permitted to create child processes, use platform bindings and load native libraries. The geometry and frame cache remain independent of the UI and PDF engine. Production source cannot add shell launches or direct network sockets. Approved process adapters can add work within their existing boundary. Existing test-only shell launches remain bound to fixed counts by file. Changes to dependency manifests, native pins, vendored code or these allowances need separate protected review. The checks operate on Git blobs and supplement the behavioral suites.

Keep the existing Rust build wrappers, GitHub lanes, installer tooling and release controllers. Changes to these interfaces also require protected review.

## Protected core interfaces

| Contract | Existing interface and obligation |
| --- | --- |
| Document identity and opened bytes | `pdf::Command` identifies an open document. `assembly::SourceSnapshot` carries its immutable bytes. Exports prepare from that snapshot even when the path on disk changes. |
| PDF engine ownership | `pdf::Worker` owns the handles. The existing engine helpers accept snapshots or worker-owned document data. UI modules send commands and consume the resulting state. |
| Rendering and cache | `pdf::Command`, the result admission in `app`, and the byte-bounded cache in `cache.rs` preserve document, page, rotation and render generation. Late results for closed or superseded views are discarded. |
| Physical and displayed geometry | `document.rs` owns layout and normalized coordinates. `pdf_units.rs` resolves effective page dimensions, and `overlay::Geometry` represents placement in millimetres. Crop, rotation and UserUnit use those existing conversions. |
| Tabs and input | Tabs in `app.rs` retain independent `document::ViewState`, search and draft state. `ui/workspace.slint` dispatches focus-aware input to the existing application commands. |
| Page operations | `pages::PagePlan` describes the desired page order and source selection. `assembly.rs` validates and produces a separate result through its bounded helper. |
| Output | `storage::ensure_separate_output` checks path and file identity against protected inputs. `storage::atomic_write` and prepared export publication preserve prior output until the new copy is ready. |
| Background work | PDF, assembly and print work reuse the existing queues and `helper_process` supervision. Admit, cancel and finish requests using their owner and generation, including when a tab closes. |
| Recovery | `recovery::Worker` owns the store and checkpoint lifecycle. `recovery::Draft` binds opened bytes, marks and review state. A newer durable checkpoint supersedes an earlier one. |
| Platform services | `platform.rs`, `native_print.rs` and `windows_print.rs` own native calls and platform-specific print behavior. The application uses their existing interfaces. |
