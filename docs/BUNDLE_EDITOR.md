# Review a bundle in Noesis

## Author

Open **Projects → Compare examples** in Noesis Review or the browser workbench. The current rules pass their own checks with Z3 available. The History tab reveals two earlier protections that failed. A project opened without an earlier snapshot can also be exported. Choose **History → Import earlier** first if the recipient needs to review a change.

Select **Export bundle**. Review the preview and expand **Inspect exact contents** before sharing. Both projects, including their descriptions, private evidence, origins, expectations and baselines, travel with the comparison. A single project includes its own review. The artifact also records engine and solver versions, settings, identities and applicable acknowledgements. Finish any case edit first. Changing an input invalidates the preview.

Select **Save bundle**. The desktop shows the export path and keeps existing files. The browser requests a download. Send only the resulting `.noesis-bundle.json` if you choose to share the review. Noesis does not send it to anyone.

## Reviewer

1. Select **Projects → Open bundle** and choose a file. On desktop, files with the `.noesis-bundle.json` suffix in the displayed project folder also appear under **Received bundles**. Use a regular UTF-8 file up to 96 MiB. Try **Impossible count**, **Withdrawn reply**, **Tightening** or **Inconsistent report** without a separate download.
2. Read **Supplied by author**. Expand the conclusions, then inspect each program's source, assumptions, invariants and cases. A digest match alone cannot establish who sent the file or whether the supplied conclusion is true.
3. Choose **Verify locally**. Check both results. For example, reproduced claims and a failed policy mean that the supplied report accurately describes a failing policy. Inspect mismatches, pending review decisions and missing solver checks before drawing conclusions. **Export independent review** saves the locally computed findings. Retain the original bundle for independent replay.
4. For a local example, select **Replay evidence** to compute outcomes under the earlier and current rules. This hypothetical test records no decision. **Find a passing alternative** explores the earlier rule when its decision rejected the evidence, otherwise the current rule. A proven minimum first minimizes the number of changed facts and then the numeric distance. An unresolved alternative carries no proof of minimality.
5. Choose **Create editable copy**. The original stays unchanged. The copy keeps the earlier snapshot and starts a fresh review. For either hidden regression, choose **Save as regression** on the first violation in History, enter a new name, choose **Expect failed** and save the case. Confirm the new failure. Use **Restore program** to restore the earlier source, baseline, policy and cases, retaining new case names. Inspect the resulting passing history, save the project if needed, then export a new bundle.
6. For **Tightening**, inspect the loss of acceptance on a build with one test. In the editable copy choose **Acknowledge changes** only if the exact change is intended. Confirm and export a bundle to retain that decision. Changing the description alone invalidates it. Opening the exported bundle for inspection leaves the supplied decision visible. Creating another editable copy requires a fresh review.

The [earlier workflow](HISTORY.md) describes how to restore individual programs and how cases match. The [CLI and SDK](BUNDLE_CLI.md) can inspect or verify the same file from an independent workspace.
