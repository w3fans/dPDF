# Windows installer build: SUCCESS

Source: `v0.1.68` / `8eecd172af0aa2ba9e2e01af5cd8ff28110174c7`

Run: https://github.com/w3fans/dPDF/actions/runs/47307731617

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
c853b7f65d3ddc24f904198e2cc7bfdfa262b1687805e220091032c7bad8f35a  build-provenance.json
7c2d9a2478138047308c7ffdefb1e4b37aee0b1d3a65eea426558f3447af1775  dPDF-0.1.68-windows-x64-portable.zip
11e6a79af9db6030d2437debebc7285ff9cf628179559b4b664d2d64fe95a6ed  dPDF-0.1.68-windows-x64.msi
```
