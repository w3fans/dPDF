# Windows installer build: SUCCESS

Source: `8386d4bab5fbed4d1c53cda7a5cc263c0d6788bc` / `8386d4bab5fbed4d1c53cda7a5cc263c0d6788bc`

Run: https://github.com/w3fans/dPDF/actions/runs/48791525811

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
873dc60780daeda20f4f6330eeffd476fcfc5b63748b0833032e0df0edc3aeb4  build-provenance.json
6336a3d4ecc2dbd9a7b5c14c1a08425fe0ff5277cd38cca1f246705df154f333  dPDF-0.1.70-windows-x64-portable.zip
44f75d3790d516a30087d44529b142abafe22c6f27bb6ead3feeee8b72acac3d  dPDF-0.1.70-windows-x64.msi
```
