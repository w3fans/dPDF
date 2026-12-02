# Windows installer build: SUCCESS

Source: `v0.1.63` / `150b53354b955b3ea91d01186b588d59a05897ab`

Run: https://github.com/w3fans/dPDF/actions/runs/46985767863

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
79b6889c052ad525166057a1ef8f69afc17b888dfecf81061b412a5c54ef8933  build-provenance.json
ef40cb487b2d7f2c9014d99d00babe51ca0bff361da9be25042933ce7c893053  dPDF-0.1.63-windows-x64-portable.zip
aa59b2d7ab408b37ef5c757c48f7f4f3f3a3d8aa36d2adfee3bb8eb510783c5b  dPDF-0.1.63-windows-x64.msi
```
