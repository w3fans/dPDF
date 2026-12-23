# Windows installer build: SUCCESS

Source: `v0.2.0` / `68d26eff06b2fcb72ec599471a47e7a0a27f8308`

Run: https://github.com/w3fans/dPDF/actions/runs/51330112769

The build job installs the per-user MSI on a isolated runner profile, runs the
installed dpdf.exe (version, PDFium probe, bundled qpdf extract), checks the
Open With registration and Start Menu shortcut, uninstalls and checks cleanup.
A FAILURE or CANCELLED result means no installer is qualified for this commit.

```
d1a63183f9d85fd8bb3ce71a4436f92bcc64eccc32f6386433715ef07413a64e  build-provenance.json
49569f2ee6940c754e40018869a65328200a293c65bcc953a778abff230c0961  dPDF-0.2.0-windows-x64-portable.zip
1ecb17a5a68e310dd4d24ddd4cbe1e6698543417ba4636ff81ef83102e7d6eae  dPDF-0.2.0-windows-x64.msi
```
