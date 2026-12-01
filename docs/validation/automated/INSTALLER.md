# Windows installer build: SUCCESS

Source: `v0.1.56` / `b675fd9072741dd59bdc3711ad28ecc90f9dfdd3`

Run: https://github.com/w3fans/dPDF/actions/runs/46660422481

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
ef70d13c9286f8fd798afe27de07ff18f95f86596c6d2ddbeba37996d7620258  build-provenance.json
3d3685001d609fc4705bb993c26299670704b504c628361bf3ac7ee61b6b1f71  dPDF-0.1.56-windows-x64-portable.zip
8d1ba051dc2de566e23d9a9aab5355553d2fb86d8d89db22a6502bb068d898be  dPDF-0.1.56-windows-x64.msi
```
