# Windows installer build: SUCCESS

Source: `v0.1.73` / `6075e0b6f8b9ccfd4f909d94ef646d081829f41f`

Run: https://github.com/w3fans/dPDF/actions/runs/51218050954

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
ce356f3d0848bba590c234cbc64334539c5a3c57222dcc136afbce52e0f16f4a  build-provenance.json
1a18dc76cf45b5e03bc167f12db5d2cc473ab1d9f871f157b98021a2a08afe69  dPDF-0.1.73-windows-x64-portable.zip
ce0ac71343c82a3fd021ee22fd57c5c83a7086837b3de7dbc45744408b5d1ef9  dPDF-0.1.73-windows-x64.msi
```
