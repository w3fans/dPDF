# Windows installer build: SUCCESS

Source: `v0.1.64` / `5db152f5a9f7e29b7bc5394364f2d8d0c6d03be8`

Run: https://github.com/w3fans/dPDF/actions/runs/46994428838

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
25f04ac838d7ab9f717d63c7055cea4924b83b9eee976f375d9ae9f846c14894  build-provenance.json
3d375c90667cb3b4417dd34f45b3dc1b5926c7fe56e1f276bffde42451bd3a7d  dPDF-0.1.64-windows-x64-portable.zip
fda65d274f8ac1e776f25d08b4dc0b6a93db91d5b318f866b1978079ab10565a  dPDF-0.1.64-windows-x64.msi
```
