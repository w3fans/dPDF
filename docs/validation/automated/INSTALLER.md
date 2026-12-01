# Windows installer build: SUCCESS

Source: `v0.1.59` / `b9afaad0f084be9985cf21c4541498585b183518`

Run: https://github.com/w3fans/dPDF/actions/runs/46741911621

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
03aaf44aafb0dda8070cf3524be4c1f96a53b2346e5beee5619db954806ca8ce  build-provenance.json
e99d9e287a7533ab183cf1d33ec3ee40328852367ffe4549e53d2c33e3a9c669  dPDF-0.1.59-windows-x64-portable.zip
774cb63f117b2ab5c10ea9a56905f587e34bcfa1934dffa2846cace1a519e5eb  dPDF-0.1.59-windows-x64.msi
```
