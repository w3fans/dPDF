# T19 Windows upgrade check and code-signing status

17 December 2026.

## Upgrade from the previous published MSI

Until now the release installer job installed and removed only the new MSI.
`packaging/windows/test-msi.ps1` already supported an upgrade case, but no
workflow passed it a previous package.

The Windows installer workflow now resolves the newest published, non-draft
`vX.Y.Z` release older than the version being packaged and downloads its MSI.
`package-preview.ps1` then runs the upgrade case in a separate work folder:

1. Install the previous MSI and confirm its version.
2. Seed preferences, a saved mark library and a recovery sentinel.
3. Install the candidate over it.
4. Check that the user data bytes and the PDF default are unchanged.
5. Uninstall.

The step is skipped only for sources that predate it. Every tag from v0.1.73
on, including v0.2.0, is therefore upgrade-tested against its predecessor.

Qualification run: [installer workflow 49929283471](https://github.com/w3fans/dPDF/actions/runs/49929283471).
It ran on this branch, which never publishes. The baseline was the published
v0.1.71 MSI (SHA-256 `d5a7627f…84426161`); the candidate was built from `main`
as 0.1.72. Results:

- PASS: older installed version upgraded to the candidate with generated user-data bytes intact.
- PASS: fresh per-user install, launch, PDFium probe, bundled qpdf, Open With and Start Menu; `.pdf` default unchanged.
- PASS: uninstall removed files, registration and shortcut, and kept preferences, the mark library and the recovery sentinel.

## Code signing

The Windows MSI and `dpdf.exe` are **not code-signed**. On first run, Windows
SmartScreen shows "Windows protected your PC" until the user chooses
**More info → Run anyway**. Installation, updates and file association work
normally after that. Signing changes no product behavior.

No certificate, account or secret is provisioned. The options are:

- **[SignPath Foundation](https://signpath.org/)**: free for open source
  projects. dPDF qualifies on paper: an OSI license, a public repository, and
  bundled components under open licenses. The certificate is issued to SignPath
  Foundation, which appears as the publisher. The project needs a published
  code-signing policy and multi-factor authentication for every team member.
  Approval is discretionary; some young projects are declined.
- **[Azure Artifact Signing](https://azure.microsoft.com/pricing/details/artifact-signing/)**
  (formerly Trusted Signing): a paid monthly subscription. Check eligibility for
  the owner's identity before relying on it.
- **Ship unsigned** with the SmartScreen step documented in the release notes
  and README.

Recommendation: do not block v0.2.0 on signing. Ship unsigned with the
documented SmartScreen step, and apply to SignPath Foundation in parallel. If it
is approved, sign from the next release on. That needs a CI signing step in the
installer workflow, which is a separate reviewed change. This is the owner's
decision.
