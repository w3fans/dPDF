# Regression and independent review

The [requirement matrix](../docs/REQUIREMENTS_MATRIX.md) inventories accepted behavior, implementation, current evidence and gaps. The [behavior contracts](behaviors.json) bind product groups to those permanent identifiers, supported platforms, executable checks and outstanding acceptance. Hosted results never supply physical output, operator use or production secure-baking approval.

Required evidence identifies the source, verification revision, lane, runtime and completed checks. A run with a missing check, duplicate result, skipped required check or different source cannot satisfy a lane. Contract or baseline changes require separate independent review. Use the current approved Git revision to read policies and run verification against candidate Git objects as data.

[CODEOWNERS](../.github/CODEOWNERS) requests review for policy, controlled verification and release paths. Requests for review are only an advisory control until GitHub branch rules are enabled. Keep the existing independent integration and release authority until the trusted check is deployed and required checks are verified against the release path.

A valid corrective change retains the original passing expectations, adds the reproducer and runs the applicable downstream suites. Deliberate failures belong in disposable worktrees or existing fixtures.

On GitHub, the trusted policy workflow reads source and review metadata using the
base revision. It fetches candidate Git objects without checking them out or
executing them. It attaches its result to the specific head commit. Re-run the
trusted workflow after a separate protected review so it reads the current
approval for that exact commit. An author cannot approve their own protected
change.

Branch protection must be installed explicitly after the workflow lands and
demonstrates a trusted result. Before enabling required checks, verify that
the registered release authority can still make its approved versioned push.
During bootstrap, the hosted evidence gate stays closed because the base
branch has no approved verifier. The workflow retains executed native and
minimum-Rust receipts for the repository owner's independent review. The
owner reviews the exact policy revision and check provenance before deploying
it. A source-policy result alone cannot complete device or release
qualification.

After an independent protected review, dispatch **Trusted engineering policy**
on `main` with the pull request number and reviewed head SHA. The workflow
checks the current target branch and head before publishing a status. GitHub's
required up-to-date review and protected-path ownership settings remain
necessary to prevent a stale review from authorizing a merge.

The source check also covers the existing inline Rust test region beginning at
an in-file test module or test attribute. A change to that region requires
review. Separately named new Python checks under `scripts/` remain additive.
This source heuristic supplements the executed suites and GitHub rules.

A hosted lane report is evidence from the configured build job. The trusted
source status evaluates its workflow and harness paths separately. Review both
results alongside their recorded source and artifact identities. Treat
candidate-controlled report content as data.

Require verification from the reviewed workflow or an independently controlled
integration actor. A required status name alone does not establish workflow
identity when contributors can create workflows with status-write permissions.
If the repository cannot require a trusted workflow, the release authority
must independently bind the approved workflow revision, candidate and reports
before integrating. Verify the approved release actor's narrowly scoped route
under the installed rule. Author approvals and a matching status label alone
are insufficient.
