# Code signing policy

Status: Windows releases (`dPDF-<version>-windows-x64.msi` and the portable ZIP)
are **not code-signed yet**. dPDF is applying to the SignPath Foundation
open-source program. Once it is accepted, Windows releases will be signed, and this
page will then state:

> Free code signing provided by [SignPath.io](https://about.signpath.io), certificate by [SignPath Foundation](https://signpath.org)

Fedora packages are signed separately by the Fedora COPR build service.

## What is signed

Only binaries built from this repository by GitHub Actions are signed:
`dpdf.exe` and the MSI installer produced by
[`.github/workflows/windows-validation.yml`](../.github/workflows/windows-validation.yml)
and [`windows-installer.yml`](../.github/workflows/windows-installer.yml) for a
numbered release tag. The installer is built from the executable that passed hosted
Windows validation for that exact commit. `build-provenance.json` and
`SHA256SUMS.txt` record the source commit and hashes.

Third-party components shipped inside the packages (PDFium, qpdf) are upstream
open-source builds and are not signed with the dPDF certificate. Licenses and
notices are in [LICENSING.md](LICENSING.md).

## Team roles

- Authors (may change source in version control without further review): the
  [repository owner](https://github.com/w3fans). This includes changes the owner
  has AI coding assistants prepare under the owner's account; they still reach
  `main` only through pull requests that pass the Linux, Windows and
  repository-policy checks.
- Reviewers: pull requests from anyone else are reviewed by the repository owner
  before they are merged.
- Approvers (decide whether a release is signed): the
  [repository owner](https://github.com/w3fans). Every signing request is approved
  manually.

Team members must use multi-factor authentication for GitHub and SignPath.

## Privacy

This program will not transfer any information to other networked systems
unless specifically requested by the user or the person installing or operating it.

dPDF opens web pages (project page, issue tracker, license, donations, links inside
PDF documents) only when the user clicks them, in the user's default browser.
