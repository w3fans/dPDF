# Windows installer build: SUCCESS

Source: `v0.1.62` / `b0fb73442e9aaa180030741586f858943fcd5ba1`

Run: https://github.com/w3fans/dPDF/actions/runs/46976756597

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
7e84bc97d92eadf044cbb38408cc1d2e19c6d5fffe158e96e14a78c754bd9072  build-provenance.json
2b69e4fb58f3e16c85f11674bb4a8a9e6b912497d5c81645efeee7b7589b0d9e  dPDF-0.1.62-windows-x64-portable.zip
c09822e58f4c89e55603829dd5975637e1f5ca057976444d6d86174750b1423c  dPDF-0.1.62-windows-x64.msi
```
