# Windows installer build: SUCCESS

Source: `v0.1.58` / `9c6487f9fa366ffe622f184180aa14c5daf71570`

Run: https://github.com/w3fans/dPDF/actions/runs/46731088431

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
689594c9f90707a82ef40d6cc1c9de107463059453b1b2fe8002fd6ee085e7cd  build-provenance.json
3200b629e3b7a936a5a9808bbacb1eeb8fa989cdef3fe308406237e16280b31e  dPDF-0.1.58-windows-x64-portable.zip
86b63044159918a0fc23bf3d7f78d16948550413bc9da036f0b7ea90dd2bb353  dPDF-0.1.58-windows-x64.msi
```
