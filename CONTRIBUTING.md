# Contributing to pixrupt

Contributions are welcome — bug reports, feature ideas, code, docs, and test images all help.

pixrupt is hosted on [Codeberg](https://codeberg.org) (Forgejo). To contribute:

- **Report a bug or propose a feature:** open an issue on the Codeberg repository. Include your OS, GPU/driver (Mesa version, Wayland or X11), and steps to reproduce.
- **Submit code:** fork the repository, push your changes to a branch on your fork, and open a **merge request** (pull request) against the upstream branch. Keep changes focused; one logical change per merge request makes review easier.

## Developer Certificate of Origin (DCO) sign-off

This project uses the **Developer Certificate of Origin (DCO) 1.1** instead of a CLA. Every commit must carry a `Signed-off-by` trailer:

```
Signed-off-by: Your Name <your.email@example.com>
```

By adding this trailer, you certify that you wrote the change or otherwise have the right to submit it under the project's license, as set out in full in the [`DCO`](DCO) file. The name and email must be real and match your commit author identity.

### How to sign off

Add the trailer automatically with `-s` / `--signoff`:

```bash
git commit -s -m "Add pixel-sort effect"
```

Forgot to sign off the last commit:

```bash
git commit --amend -s --no-edit
```

Sign off a whole branch of existing commits:

```bash
git rebase --signoff main
```

Merge requests whose commits are not signed off will be asked to amend before merge.

## Note on a possible future CLA

This project currently uses **DCO only** — no CLA, no copyright assignment. If commercial or dual-licensing is pursued in the future, the project may adopt a Contributor License Agreement at that point. This note is informational so contributors are aware; nothing is required of you today beyond the DCO sign-off above.
