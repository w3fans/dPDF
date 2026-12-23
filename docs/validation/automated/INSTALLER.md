# Windows installer build: SUCCESS

Source: `v0.2.1` / `a3d43183b23e688be1fb8c07ff9e6e75a6e3d344`

Run: https://github.com/w3fans/dPDF/actions/runs/51438874287

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
325bf825e50c9271de6585c4c6c645bad651771316cd999edef464dc1a16f2d7  build-provenance.json
21cf39bee40246fb1cfe68f8d9c4dc44a6928d26efd2f7b657a41f86e0063d1b  dPDF-0.2.1-windows-x64-portable.zip
fdcf3ddd6d284872370244540d500e3255c8f8da7ae6ef77eefd847a59525e53  dPDF-0.2.1-windows-x64.msi
```
