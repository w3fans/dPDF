# Windows installer build: SUCCESS

Source: `v0.1.55` / `dc01fd103b4e14bef07f6df716d267aac6c629ee`

Run: https://github.com/w3fans/dPDF/actions/runs/46532396361

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
fb9ac8db86137770c91ce696f0b09de8d288008062c87ab072e07e374e9734ef  build-provenance.json
ad2bc0560516b8eb4fa6d64e626604c3b4793d793149b967ca3f0e406e28d323  dPDF-0.1.55-windows-x64-portable.zip
d214e15278efb08b3441d3cd20cd0b6249f6d06cab0a48bcf54541320e62e563  dPDF-0.1.55-windows-x64.msi
```
