# Windows installer build: SUCCESS

Source: `b0fb73442e9aaa180030741586f858943fcd5ba1` / `b0fb73442e9aaa180030741586f858943fcd5ba1`

Run: https://github.com/w3fans/dPDF/actions/runs/46980676831

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
4cbfbdf1ee261203a9ce7e0f7b346ba5fa2567a902502d5a591cfaec90e0e65f  build-provenance.json
800bc6506608c88b8d478a0046dd269a27d3f11341939cbcde1a106de2ea7849  dPDF-0.1.62-windows-x64-portable.zip
dc2dde8d7ecd5a21a4d76988a68f8972a7d145e521993934791b509a0f6df5b1  dPDF-0.1.62-windows-x64.msi
```
