# Windows installer build: SUCCESS

Source: `docs/v020-readiness` / `78d04b78dc071b88019f5a36d3e56641f78acb78`

Run: https://github.com/w3fans/dPDF/actions/runs/49929283471

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
169e29040623cfd851e98c812db86d0ca737039b7f09c2aa64a804c8ee16386e  build-provenance.json
00fa0a30a338062d8b48fd8bc5676e079f40468561c1c26d30cc48878a5d3bf5  dPDF-0.1.72-windows-x64-portable.zip
7270762928baf2411cd54378f87d56dee8e4964dfea29d36db52cfa5ff823943  dPDF-0.1.72-windows-x64.msi
```
