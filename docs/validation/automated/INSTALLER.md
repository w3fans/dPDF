# Windows installer build: SUCCESS

Source: `v0.1.57` / `74a7a07af650b3d8315cbd7280c38196a919180a`

Run: https://github.com/w3fans/dPDF/actions/runs/46664599106

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
d5c804eee46c6dfcd3761550af634a34bbaab711c97781f9f0814e218de2edbc  build-provenance.json
ae78d5f5c709eade7e9a7242cddc3a27015cc79cd61226eb4240247a331a6949  dPDF-0.1.57-windows-x64-portable.zip
baf101f39b729e863b1b033e379197003004a46fe78bda9deb8b5c312b162a27  dPDF-0.1.57-windows-x64.msi
```
