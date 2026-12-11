# Windows installer build: SUCCESS

Source: `v0.1.71` / `914f45f0c5b3298998a7e391ea214761af8a4347`

Run: https://github.com/w3fans/dPDF/actions/runs/48807875192

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
9cdd0c7988e7a614b9a489cad9834b5096f27ae7dfc0b2145046f258b91fd333  build-provenance.json
342746a2eb647fae4a8668c640ab65a6437310f17e9a615d38ae46648589ecfd  dPDF-0.1.71-windows-x64-portable.zip
d5a7627fe615104abd40b57efca91b8ea2fabc13d43e9125331c6d9a84426161  dPDF-0.1.71-windows-x64.msi
```
