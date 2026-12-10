# Maintainer-only development documents

This repository is public. Do not commit private specifications, internal agent prompts, customer/project data, credentials, or diagnostic exports to its branches, tags, issues, or release assets.

Keep maintainer-only documentation in an access-controlled private repository or in the local `private-docs/` directory, which is intentionally excluded from version control. The directory is local to each checkout; it is not distributed with the public repository. `.gitignore` is an accidental-tracking safeguard, not an access-control mechanism; never force-add the directory, and check staged changes before committing. A separate branch or folder in a public repository does not make its contents private.

Public contributions should continue to follow `CONTRIBUTING.md`, `SECURITY.md`, and the repository's existing public documentation. Do not change repository visibility or publish internal material without maintainer authorization.

## Owner-approved development baseline (2026-12-10)

The initial V2 engineering specification and agent implementation prompt in `engineering/v2/` are intentionally tracked in the public repository at the owner's explicit request. This is a limited exception, not authorization to publish future private audits or secrets. Keeping them outside `docs/` avoids adding them to the Pages publishing directory, but they are still publicly readable in GitHub and Git history.

For the future release split, see `engineering/v2/03-PUBLIC-RELEASE-ARCHITECTURE.md`. No repository visibility, release, or Pages configuration is changed by this documentation commit.
