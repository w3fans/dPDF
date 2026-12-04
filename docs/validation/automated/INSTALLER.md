# Windows installer build: SUCCESS

Source: `v0.1.65` / `da4e8f78c8fa38d4d3a890a3b31a213636064399`

Run: https://github.com/w3fans/dPDF/actions/runs/47285312175

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
979b9d3674880b67b844a75c177832c4c11ce604e4ca259aa990772d95830a51  build-provenance.json
c5d3636c72b4b77f474a1a4d4994598c64ec2299b27dcbb29c13753eb38722e1  dPDF-0.1.65-windows-x64-portable.zip
803516cd3c08a66b84f151a0a3a7904993cbff2eb705a2db74807962645cedf1  dPDF-0.1.65-windows-x64.msi
```
