# Windows installer build: SUCCESS

Source: `v0.1.69` / `8a532cf3a44c320878c1554ec26ba8c34f9941b1`

Run: https://github.com/w3fans/dPDF/actions/runs/47315610345

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
087228bb76c057a54b9a3a4ab753e09d6452cb78bbc57be37c5fc41f13846a2a  build-provenance.json
887203347c54c478b865d0b87848f0fe0d2a044ad00687ecaa45fc8ab02a5b48  dPDF-0.1.69-windows-x64-portable.zip
55a94e984303b129d81014bbac453a23315af6c2cc67f25741ea2310fec162aa  dPDF-0.1.69-windows-x64.msi
```
