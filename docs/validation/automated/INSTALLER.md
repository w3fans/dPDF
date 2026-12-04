# Windows installer build: SUCCESS

Source: `v0.1.66` / `617a64811b51e5df59861470d93edc4e40bd24a8`

Run: https://github.com/w3fans/dPDF/actions/runs/47292471124

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
af41cd888d37e145e76ff5c6423132157cefc1216c58eb46d6cef27f4c60f77c  build-provenance.json
37d7be2de0a71fd3655e30bd643b253635f27d268c9dd746080f663d3071a602  dPDF-0.1.66-windows-x64-portable.zip
72f07c1816b5fbe31316f7a6faa38394802a4055b5300aa789a1c93b4c65ebb9  dPDF-0.1.66-windows-x64.msi
```
