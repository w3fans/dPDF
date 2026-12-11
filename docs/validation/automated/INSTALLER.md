# Windows installer build: SUCCESS

Source: `f0ec7b3b7cabd8d95378f93ac5c8dbd60be8bbc4` / `f0ec7b3b7cabd8d95378f93ac5c8dbd60be8bbc4`

Run: https://github.com/w3fans/dPDF/actions/runs/48751909459

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
12f51023aafe71adfda0b1d5ed57ddb070759f52814bb1d0f059dd70a4db4830  build-provenance.json
4a92fcb28e5541ab767f4fc4bccb770fde2804c4006228ef96fe025e947b467f  dPDF-0.1.70-windows-x64-portable.zip
2f17cb4b048f3f011fd79bc276ca37ac432e8909b05b748d63e82a2821d0b055  dPDF-0.1.70-windows-x64.msi
```
