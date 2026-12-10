# Releases Howto

This guide documents how we do releases, A to Z. The goal is that any team
member can do a release, and knows what steps and which roles are involved.

## Assumptions

- The main git branch is stable and always in a runnable state
- The definitions of done of any merged feature always includes relevant
  documentation we can refer to (config file changes, schema changes, etc)
- The definitions of done of any merged feature always includes any relevant
  unit-, integration and/or end-to-end tests (i.e., features are tested)
- You have `cargo-edit` installed

## What constitutes a release?

A release is a commit in our Git repository that we tag with a [semver][1]
version tag, and for which we make source code and binaries available.

To do a release, we have a whole bunch of steps we execute. Some of these steps
are manual, some are automated in our CI/CD environment. This guide documents
all those steps, enabling the reader to go through them sequentially, when doing
a release themselves.

## Doing a release

This section of the guide documents all the steps we do when we do a release.

### Step 1: Freeze git main branch

To avoid someone accidentally or otherwise sniping in another change, you can
temporarily "freeze" the main branch. To do this in GitLab, you can follow these
steps:

1. Go to the project page, click `Settings`, go to `Repository`;
2. Click `Expand` on `Branch rules` and see the `main` branch there;
3. Set `Allowed to merge` to specifically **your** user account;

After doing the above, no one except you can merge to the `main branch`.

Don't forget to undo the above when you're done (at least after you've completed
steps 6 and 7).

### Step 2: Make sure the release on Jira is green and complete

We use [Jira Releases][2] (also sort-of interchangably called "versions") to
keep track of things we want to have in a release and administrate for which
Jira items code has been merged within the release period for that version. When
you go to our `PVW` project page on Jira, and click on the "boat" icon on the
left, you'll see our releases page.

For the version you want to release, have a look at the progress bar. When you
click on the release, you'll see all issues in it - essentially, you want all
issues to be in the `Done` state (except possibly for the ones which are related
to doing the release work itself).

If there are still issues `In Progress` or otherwise, have a chit-chat with the
relevant folks with regards to status and discuss with the product owner. When
an issue is still far from done but important for this release, it effectively
blocks the release - you need to wait until the issue is done. Alternatively,
you and/or the product owner might decide that the issue can be moved to the
next release. In this open subtasks under the `In Progress` issues can be moved
to the backlog and the `In Progress` issue can be moved to done. For certain
issues an exception can be made; these issues will be partly released and thus
will get multiple fix versions in the future.

The `nightly-git-jira-check` job automatically keeps Jira issues up-to-date with
GitLab MRs by setting the correct fixVersion based on merged branches. So by the
time you're prepping the release, Jira should already reflect the correct state,
but it is advised to verify the job log of `nightly-git-jira-check`. This job
also checks and logs other inconsistencies:

- Issues with the wrong version
- Issues with multiple fixVersions
- MRs with source branches that do not contain an existing Jira item

In the latter case this cannot be synced/corrected automatically. In job
`verify-release-check`, which runs manual in the main pipeline, an artifact is
created in which all MRs that are missing a Jira key are logged. Add this file
to the release ticket in Jira or a separate ticket belonging to the release to
ensure a quick way to determinate what has been released.

### Step 3: Make sure Figma links are up-to-date in README.md

We have links to Figma in our `README.md` file. We always update these before we
tag the release. Obtain the up-to-date links from the UX team, create an MR and
update the README.

### Step 4: Confirm appropiate tests and reports have been done for this release

We do most testing in an automated fashion using our CI/CD pipeline. There are
however still a few things we confirm. Most notably:

- Stable main pipeline (CI/CD pipeline for main is green)
- Automated nightly E2E testsuite successful
- Manual E2E testsuite executed and green (there is a metric in our quality time
  instance that our software quality engineer uses for this, you can ask him for
  the link)
- OSV scanner ran and results accepted (see `osv-scanner` job in pipeline)
- ZAP scanner ran and results accepted (see ZAP in Quality Time)
- Trivy scan ran and results accepted (See Check `trivy-scan` job in
  `Trigger vulnerability scanning` pipeline)
- Dependency check ran and results accepted (see `dependency-check` job in
  pipeline)
- SBOM uploaded to Dependency-track and results accepted (see
  `upload-sbom-to-dependency-track` job in pipeline)
- No blocker or critical Sonar findings (you can check our Sonar instance for
  these findings, ask around for the link if you don't have it)
- AI a11y scan ran and evaluated (see the accessibility violations in Quality
  Time) and actual a11y issues are reported in Jira as bugs.
- Nightly performance test pipeline ran and results accepted

The manual E2E tests are usually executed by the test automation engineer.

The confirmation of the acceptability of the tests and any required reports is
done by our software quality manager. He will e-mail our shared e-mail account,
the software delivery manager and the product owner with their approval and/or
any remarks or findings.

If there are any findings which can't be accepted or worked around, they will
probably block the release and need to be addressed or otherwise accepted before
further release-steps can occur.

### Step 5: Release approval

The release in Jira is green, manual and automated testing is done and the other
things we confirm in the previous step are all ok or accepted. The product owner
_and_ the software delivery manager now need to reply to the e-mail from the
software quality engineer (see previous step) with an approval for release. The
software delivery manager and the product owner CC the shared e-mail account and
the technical team members who are executing the release.

When you have received this CC and it contains the approval from _both_ the
product owner and the software delivery manager, you can continue onwards with
the steps to execute the release.

If for some reason the release is not approved, then we as a team need to
address any issues and concerns raised by the PO and/or SDM before further
release-steps can occur.

### Step 6: Set release version and tag

We are now ready to tag the release in our git repository. Before we create the
tag though, we need to make sure that a couple of project files contain the
right version also.

In the `scripts` subdirectory you'll find the `version.sh` release helper. It's
a straightforward tool that assists you in setting the version of our components
and can show you which versions we have already.

Start a new MR and run `version.sh -s RELEASE_VERSION` (where `RELEASE_VERSION`
is something like `v0.2.2`). Run `git status` to see what changed and verify the
sanity of the changes (should be small and easy to comprehend).

Remove the `(dev)` from the release notes header of this version.

Get the MR merged and after merge, run `git tag RELEASE_VERSION` (where
`RELEASE_VERSION` is something like `v0.2.2`). After tagging, push the tag with
`git push --tags`.

### Step 7: Set development version

Immediately start a new MR to set the development version. To do so, run
`version.sh -s DEVELOPMENT_VERSION` (where `DEVELOPMENT_VERSION` is something
like `v0.2.3-dev`). To clarify, when you set a version like `v0.2.3-dev`, you
are indicating that this is the development version of the upcoming `v0.2.3`.
This development version `v0.2.3-dev` will remain set in the component project
files, until we are ready to release, which then leads us to repeat the cycle,
set `v0.2.3` and tag, set the next dev version, etc.

Add a new release notes file for the new development version, with the name
`vX.Y.Z.md` and the content:

```
# vX.Y.Z (dev)
```

After you've set the development version, merge the MR. It is best if this is
done quickly so people don't accidentally start doing work under the older
version tags.

### Step 8: Collect build artifacts for release

We currently (2025-12-17) collect 6 artifacts from our GitLab CI/CD pipeline:

- `wallet-sbom_vX.Y.Z_generic.zip`: The software-bill-of-materials for this
  release.
- `wallet-issuance-server_vX.Y.Z_x86_64-linux-glibc.zip`: The wallet issuance
  server for issuers with migrations binary, for glibc-based Linux systems built
  with Debian trixie.
- `wallet-issuance-server_vX.Y.Z_x86_64-linux-musl.zip`: The wallet issuance
  server for issuers with migrations binary using statically linked musl.
- `wallet-verification-server_vX.Y.Z_x86_64-linux-glibc.zip`: The wallet
  verification server for relying parties with migrations binary, for
  glibc-based Linux systems built with Debian trixie.
- `wallet-verification-server_vX.Y.Z_x86_64-linux-musl.zip`: The wallet
  verification server for relying parties with migrations binary using
  statically linked musl.
- `wallet-web_vX.Y.Z_generic.zip`: The javascript helper library for issuers and
  relying parties, to assist with integrating issuers and relying party
  applications with the wallet platform.

There is a separate job `create-release-artifacts` you can run to automatically
assemble these artifacts from the other artifcats of our GitLab CI/CD pipeline.
It also includes a SHA256SUMS file you can use to check the SHA256 sums
generated by GitHub. Upload the zip files as the artifacts of the release.

Note about uploading artifacts automatically: Currently the above is manual. We
have an issue on Jira which is about creating an artifact uploader. This utility
is called `uploader.mjs` and can talk to the GitHub releases API and add binary
artifacts to a release. The idea is that there is a job in our pipeline that can
invoke this utility and create or update a release with relevant binary
artifacts.

### Step 9: Create a release description

Here is a template for the release description (this is a large body field which
contains markdown describing a given release on GitHub). Make sure you replace
`DAY`, `MONTH`, `YEAR`, `A.B.C`, `X.Y.Z`, `CONDITIONAL_PRE_RELEASE_WARNING`,
`OPTIONAL_RELEASE_STORY`.

```
Release date: DAY of MONTH, YEAR

  * All commits in this release: https://github.com/MinBZK/nl-wallet/compare/vA.B.C...vX.Y.Z
  * Documentation for this release: https://minbzk.github.io/nl-wallet/vX.Y.Z/index.html

We have the following artifacts as a part of this release:

  * `wallet-sbom_vX.Y.Z_generic.zip`: The software-bill-of-materials for this
    release.
  * `wallet-issuance-server_vX.Y.Z_x86_64-linux-glibc.zip`: The wallet issuance
    server for issuers with migrations binary, for glibc-based Linux systems
    built with Debian trixie.
  * `wallet-issuance-server_vX.Y.Z_x86_64-linux-musl.zip`: The wallet issuance
    server for issuers with migrations binary using statically linked musl.
  * `wallet-verification-server_vX.Y.Z_x86_64-linux-glibc.zip`: The wallet
    verification server for relying parties with migrations binary, for
    glibc-based Linux systems built with Debian trixie.
  * `wallet-verification-server_vX.Y.Z_x86_64-linux-musl.zip`: The wallet
    verification server for relying parties with migrations binary using
    statically linked musl.
  * `wallet-web_vX.Y.Z_generic.zip`: The javascript helper library for issuers
    and relying parties, to assist with integrating issuers and relying party
    applications with the wallet platform.

## Notes

**CONDITIONAL_PRE_RELEASE_WARNING**

**OPTIONAL_RELEASE_STORY**

## Changes

See: https://github.com/MinBZK/nl-wallet/blob/vX.Y.Z/wallet_docs/release-notes/vX.Y.Z.md
```

Note on `CONDITIONAL_PRE_RELEASE_WARNING`: When you mark this release as a
pre-release, you need to include the following sentence here: "This is currently
a pre-release; as such it may contain issues we're not aware of and might not
contain full documentation for any introduced changes. A pre-release is intended
for testing purposes and is not production ready, use at your discretion."

Note on `OPTIONAL_RELEASE_STORY`: You can include a paragraph or two here which
details what is special about this release, highlight some features or good to
knows, like config-file-format changes, schema changes, etc.

Note about `Changes`: Ensure that this file exists with the proper filename.

After you've created the above release description, save it somewhere so we can
use it in the next step where we're going to create the actual GitHub release.

### Step 10: Create GitHub release from tag

When you visit our GitHub page, you should now see all the additional commits
and the version tag you've previously set to indicate the release. This version
tag will point to the head of the repository and will not have an associated
release yet.

1. Go to the _Releases_ page and click on the _Draft a new release_ icon. You'll
   be presented with a release creation page;
2. Click on _Choose a tag_ and select the version you want to create a release
   for (normally the latest one for which you did all the previous steps);
3. As title, write: `Wallet X.Y.Z`, where `X.Y.Z` is the version number you're
   releasing (i.e., should match tag without the `v` prefix);
4. Add the previously collected/created zip files;
5. Insert the previously created release description markdown in the body text
   of this release;
6. Enable the _Set as a pre-release_ flag;
7. Click on _Publish release_;

Note on setting the pre-release flag: We always set this flag when doing an
initial release. A versioned release like we've just created is also going
through a larger scale testing and deployment phase through the operations team.
When they have finished their testing phases and obtained their relevant
approvals, a go-ahead could be given to unset the pre-release flag. This is an
asynchronous process and never blocks the release itself (i.e., don't wait, just
leave the release marked as pre-release until someone comes around later on to
tell you/us that a specific release can have the pre-release flag removed)

Note on removing a pre-release flag: This usually only happens when the software
is fully vetted by the operations team and deemed ready to run on our production
backend. When the flag is removed (and so becomes a considered-stable release),
don't forget to remove the `CONDITIONAL_PRE_RELEASE_WARNING` paragraph from the
release description.

### Step 11: Update Jira releases

After publishing the release, find someone with the required Jira permissions
and ask them to mark the current version as `Released` and create the next
release version in Jira.

## Release Checklists

### Pre-Approval Checklist (Steps 1-4)

The checklist below can be used to verify everything is in place before release
approval can be requested by the software quality engineer. Alternatively it can
be used to explain possible exceptions from the different aspects and steps.

| Aspect/Step                                                  | Ok/Nok | Explain                                                                                          |
| ------------------------------------------------------------ | ------ | ------------------------------------------------------------------------------------------------ |
| Jira release is green - all issues in Done state             |        | Verify progress bar on Jira releases page, check all issues are Done except release-related ones |
| `nightly-git-jira-check` job log verified                    |        | Check job log for inconsistencies: wrong versions, multiple fixVersions, missing Jira keys       |
| `verify-release-check` artifact reviewed and added to Jira   |        | Artifact with MRs missing Jira keys added to release ticket                                      |
| Figma links updated in README.md                             |        | Obtain up-to-date links from UX team, create and merge MR                                        |
| Main pipeline is stable and green                            |        | Verify CI/CD pipeline for main branch is green                                                   |
| Automated nightly E2E testsuite successful                   |        | Check nightly E2E test results are green                                                         |
| Manual E2E testsuite executed and green                      |        | Verify with test automation engineer, check Quality Time metric                                  |
| OSV scanner ran and results accepted                         |        | Check `osv-scanner` job in pipeline                                                              |
| Dependency check ran and results accepted                    |        | Check `dependency-check` job in pipeline                                                         |
| SBOM uploaded to Dependency-track and results accepted       |        | Check `upload-sbom-to-dependency-track` job in pipeline                                          |
| Trivy scan ran and results accepted                          |        | Check `trivy-scan` job in `Trigger vulnerability scanning` pipeline                              |
| ZAP scanner ran and results accepted                         |        | Check ZAP results in Quality Time                                                                |
| No blocker or critical Sonar findings                        |        | Check Sonar instance for blocker/critical findings                                               |
| A11y scan evaluated and issues reported to Jira              |        | Check AI a11y scan results in Quality Time, actual issues reported as bugs                       |
| `Nightly performance test` pipeline ran and results accepted |        | Check nightly performance test pipeline results                                                  |

### Final Release Verification Checklist (Steps 5-11)

Use this checklist to verify all steps have been completed after release
execution:

| Aspect/Step                                 | Ok/Nok | Explain                                                                             |
| ------------------------------------------- | ------ | ----------------------------------------------------------------------------------- |
| Release version set and MR merged           |        | `version.sh -s vX.Y.Z` executed, MR merged successfully                             |
| Release tag created and pushed              |        | `git tag vX.Y.Z` executed, tag pushed with `git push --tags`                        |
| Development version set and MR merged       |        | `version.sh -s vX.Y.Z-dev` executed, MR merged quickly                              |
| Main branch unfrozen after tagging          |        | GitLab protected branches settings reverted to original state                       |
| All 6 build artifacts collected             |        | `create-release-artifacts` job executed, all zip files downloaded                   |
| Release description created                 |        | All placeholders replaced: DAY, MONTH, YEAR, A.B.C, X.Y.Z, warnings, optional story |
| Release notes file exists                   |        | `wallet_docs/release-notes/vX.Y.Z.md` file exists and is complete                   |
| GitHub release created from correct tag     |        | Release created from vX.Y.Z tag                                                     |
| GitHub release title correct                |        | Title format: "Wallet X.Y.Z" (without 'v' prefix)                                   |
| All artifacts uploaded to GitHub release    |        | All 6 zip files uploaded to GitHub release                                          |
| Release description added to GitHub release |        | Complete release description markdown inserted                                      |
| Pre-release flag set                        |        | "Set as a pre-release" flag enabled                                                 |
| GitHub release published                    |        | Release successfully published on GitHub                                            |
| Jira version marked as Released            |        | Someone with the required Jira permissions marked the current version as `Released` |
| Next Jira release version created          |        | Someone with the required Jira permissions created the next release version         |

## References

[1]: https://semver.org/
[2]: https://www.atlassian.com/agile/tutorials/versions/
