# Windows installer build: SUCCESS

Source: `v0.1.60` / `d40f8c87719ac10ddba30b6d982b99ab39e07067`

Run: https://github.com/w3fans/dPDF/actions/runs/46954201883

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
2b352ddf45b4168fa9c656bf9807044edb41d5bd8843e977c6d92603480539eb  build-provenance.json
a7063e92da632a6e6f0685e4281b73a1aa006b6fdb0ffe4c458b47783dd6ae72  dPDF-0.1.60-windows-x64-portable.zip
95fb88acbf0fd70e265c3cd92d9978bc975a05dd83dc08d38587c57aa24b28a4  dPDF-0.1.60-windows-x64.msi
```
