# Windows installer build: SUCCESS

Source: `50486353cff6b061d8b017309a77c33fa1af2c8f` / `50486353cff6b061d8b017309a77c33fa1af2c8f`

Run: https://github.com/w3fans/dPDF/actions/runs/46590845716

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
c436172205699dca334c74087316d9c8c0c713d9d2d9b7a45de75b2dcdba1a90  build-provenance.json
4fdaadc6f15be23a457de4392576ccd673b9d3695d8a31d8fc7b6cc9d7c20879  dPDF-0.1.55-windows-x64-portable.zip
256f8dfd2df26ec6fb4d0da42e36a3509d14ee282697a6886720b186ec120831  dPDF-0.1.55-windows-x64.msi
```
