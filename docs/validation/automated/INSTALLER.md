# Windows installer build: SUCCESS

Source: `v0.1.61` / `4e5bf617a26e95b311e41dac7fb30a76a2b32882`

Run: https://github.com/w3fans/dPDF/actions/runs/46965167394

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
48ad9b7e50ac6d21dff3be4d398ee2916ad418acc3bc59b0126ba0ca34f50da3  build-provenance.json
62f67a4f34334e554e48551acbb9b673faf59d8627e5221a2d1b66e713861302  dPDF-0.1.61-windows-x64-portable.zip
04440d2c7bb79d42a0fde950889f29a661b38bca12ceefc10e425342d4017d8b  dPDF-0.1.61-windows-x64.msi
```
