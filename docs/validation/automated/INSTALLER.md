# Windows installer build: SUCCESS

Source: `v0.2.4` / `c826d964a4ae778d4770e2fefac27c5c50e68a6b`

Run: https://github.com/w3fans/dPDF/actions/runs/52194628617

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
eb1d5172c0a24252eb7eea3f3f83d8fe6ef40cb1f298bee0d55e978d579e8970  build-provenance.json
0e30a452ea322fa76bfdbe8e9c0fb9b2ef301fbef00042503fa81be3d92b306c  dPDF-0.2.4-windows-x64-portable.zip
06d9849ef03c7d284dda8accb684d7c2beb1caa9e1d1c438556bdabdbd86ebe4  dPDF-0.2.4-windows-x64.msi
```
