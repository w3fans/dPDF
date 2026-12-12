# Windows installer build: SUCCESS

Source: `v0.1.72` / `3a5ca8a0507a9427dae0d1119f7861d81334df37`

Run: https://github.com/w3fans/dPDF/actions/runs/48946782925

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
b51a69dcb9ed16db389e2e69608a0e6f3574573d5d6d63be0c9949848df967ac  build-provenance.json
df5fdd2fa0a954c9bf60d947d6960bbfb66d784af585a3f97302b05494aa0acf  dPDF-0.1.72-windows-x64-portable.zip
b3cdcbde16525ecd289fb5b47c203e0d6cc3f3ba5d902347dca44b47a95c1262  dPDF-0.1.72-windows-x64.msi
```
