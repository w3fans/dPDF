# Windows installer build: SUCCESS

Source: `v0.1.70` / `72bc311f4e992c555192c6097d63cf83594f0735`

Run: https://github.com/w3fans/dPDF/actions/runs/47322841456

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
b2af06dd70c9c9f89dd011a7b2b7069e7804a91d6ae24fe14eac03c1cfb3d7e0  build-provenance.json
47e87ad778241fb48ef00d5df573d2e135862380f5fdf1f60e2c495c1fbd2bf3  dPDF-0.1.70-windows-x64-portable.zip
ffbf92252011bbba8f7976bbf78206c24ba50af85dd3f48c26155a64d50df536  dPDF-0.1.70-windows-x64.msi
```
