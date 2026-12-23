# Windows installer build: SUCCESS

Source: `v0.2.2` / `42c80e850a87588962adc99ac0933f7f28ad5e02`

Run: https://github.com/w3fans/dPDF/actions/runs/51453976655

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
bff2b9901ff436ad9a0e4660571d411f7888da30210daab3187ea45981079d7a  build-provenance.json
ea87d4e5d4f406f90ea5a423970dfa1b92cb631f6f198ea0b6b2914521872a10  dPDF-0.2.2-windows-x64-portable.zip
428102eba6094532feaa91a50285562d7d22f24d16fc7069342deb2ad46b5d71  dPDF-0.2.2-windows-x64.msi
```
