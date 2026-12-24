# Windows installer build: SUCCESS

Source: `v0.2.3` / `6d7d62fd68c9e3c422c280c0b573d9525a0c7b9f`

Run: https://github.com/w3fans/dPDF/actions/runs/51547066881

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
ec43559efcd794dab1d65572bbc2559b5e91b63983decf8932b01d862dfceb8e  build-provenance.json
d8c96cf20b642dd312fe9ae546190b2c4ecf60d29b9141813ccc5848a4441b0f  dPDF-0.2.3-windows-x64-portable.zip
535457695cef9c6a54179e7a9636a4229d9016653f06ce431483b777d8af35da  dPDF-0.2.3-windows-x64.msi
```
