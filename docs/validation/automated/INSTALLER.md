# Windows installer build: SUCCESS

Source: `v0.1.67` / `2819c5b9498e232879f1ad83400b723682f8e0da`

Run: https://github.com/w3fans/dPDF/actions/runs/47299542439

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
34f7f9d7b110c2be6e689e140ca15b0f6e91e0c7422e75bb7e81aeb5ed62d7e3  build-provenance.json
c0c9c29d08a441b0c47e40c59305792f00bedf6ac0fa6d0b788fa7d915630824  dPDF-0.1.67-windows-x64-portable.zip
81d98a2670f53293822d724014febdefc299ec08d0ac4114d987f787cc193451  dPDF-0.1.67-windows-x64.msi
```
