# Stable reader readiness — 17 December 2026

This supersedes the [29 November readiness record](T20-reader-readiness-2026-11-29.md).
It lists every v0.2.0 gate from the [implementation plan](../IMPLEMENTATION-PLAN.md#t20--milestone-acceptance-and-release-handoff)
with its current state. **No known correctness failure is open. The remaining
gates need the owner: the desktop walkthrough, paper printing and approval.**

## Candidate

- Source: `main` after this record merges. It contains #155 (Windows validation
  and packaging from one tested executable, fair mark-metadata locking) and #156
  (page-plan limit, Windows review-print check, mark-metadata field
  preservation).
- Next step: the release authority cuts **v0.1.73** from that source. The owner
  runs the [v0.2.0 owner checklist](../../validation/v0.2.0-owner-checklist.md), the one-hour form of [Scenario A](../../TESTING.md#scenario-a--first-stable-milestone),
  on the published v0.1.73 packages for Fedora and Windows. Record the
  executable SHA-256 from each installed package with the results.

## Gates

| Gate | State | Evidence or remaining step |
| --- | --- | --- |
| T01 release-adapter tests | PASS | Public suite in CI. The installed controller selects `v0.2.0` from `0.1.73` for the `stable` intent (preflight query, 17 December). |
| T02 requirements and evidence | PASS | Matrix header, PDFium row and Windows gate updated in this change. |
| T03 helper bounds | PASS | Lifecycle stack merged. Physical print checks continue under T09. |
| T04 toolbar and keyboard | PASS | Implementation and generated checks. Native visual acceptance is part of T06. |
| T05 performance | PASS on Fedora | [56 real documents](T05-office-corpus-2026-12-17.md): median first page 22.5 ms, maximum 97 ms, at most 132 MB resident. [December fix replays](T05-T06-december-fix-replays-2026-12-17.md) on the signed package. Perceived speed on Windows: [owner checklist](../../validation/v0.2.0-owner-checklist.md) §2. |
| T06 desktop input | PENDING owner | Automated private Wayland and X11 controls and hosted Windows desktop checks pass. GNOME and Windows Explorer input, clipboard, resize and scaling: [owner checklist](../../validation/v0.2.0-owner-checklist.md) §1–§3. |
| T08 Windows print | DECIDED | Keep the qualified GDI path for v0.2.0 ([decision](T08-windows-print-measurements-2026-11-29.md#optimization-decision)). R-PRN-6 compact Windows jobs stay open after v0.2.0. |
| T09 physical print | PENDING owner | Page 7, the 1-3,7 range, actual size (40 mm ruler mark, ±1 mm) and fit to page on both platforms: [owner checklist](../../validation/v0.2.0-owner-checklist.md) §4. [Fixtures](T09-physical-print-2026-11-29.md). |
| T19 packaging | See [T19 record](T19-windows-upgrade-signing-2026-12-17.md) | Fedora upgrades verified through v0.1.71. Windows installer builds now include an upgrade from the previous published MSI. The Windows packages are unsigned. |
| Windows gate | DECIDED | Owner decision (16 December 2026): manual Windows walkthrough plus hosted Windows validation; automated runs on the Windows test machine are not required. |
| Scenario A acceptance | PENDING owner | Final row of the checklist on each platform. |

## Cutting v0.2.0 after acceptance

1. Record the results. On FAIL, fix through a normal PR and cut another preview
   (v0.1.74 or later), then repeat only the affected checklist rows.
2. On all PASS, merge one PR that adds an **Unreleased** changelog entry. The
   version adapter refuses a release without one, and the entry becomes the top
   of the v0.2.0 notes. Example: "First stable reader: Scenario A accepted on
   Fedora and Windows; see the acceptance record." Change no source code in that
   PR.
3. On the release workstation: `./release.sh upstream`, then `./release.sh stable`.
   The command runs the full release checks and then tags, pushes and publishes
   the GitHub release as **Latest** without a further pause. The owner's
   acceptance is the hold point, so run it only after step 2.
4. Verify delivery as for previews: the GitHub page, signed COPR builds for
   Fedora 44/45, and Windows MSI/ZIP built from the tag's validated executable.
   The v0.2.0 binary differs from the tested v0.1.73 only in version metadata.
   Confirm with `git diff v0.1.73 v0.2.0 --stat`, which should list only
   release metadata files.
