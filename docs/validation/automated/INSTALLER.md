# Windows installer build: SUCCESS

Source: `v0.2.5` / `ce692a7c511ad9e34d61589d221ccd5a943d0d97`

Run: https://github.com/w3fans/dPDF/actions/runs/52237086717

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
fa36c27cc65fde115b360639f079cc5d3d75f6b037c789e3d83ee6428b8cdfe5  build-provenance.json
5be62214204b8955decea0f98077882d7ed36411af151d54fc2ead036f0a72bd  dPDF-0.2.5-windows-x64-portable.zip
b8a2b04df1aee37024207dd997b4427a70cd3d662a4b1561cbe735383560fd8b  dPDF-0.2.5-windows-x64.msi
```
