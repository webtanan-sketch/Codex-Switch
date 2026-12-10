# Maintainer-only development documents

This repository is public. Do not commit private specifications, internal agent prompts, customer/project data, credentials, or diagnostic exports to its branches, tags, issues, or release assets.

Keep maintainer-only documentation in an access-controlled private repository or in the local `private-docs/` directory, which is intentionally excluded from version control. The directory is local to each checkout; it is not distributed with the public repository. `.gitignore` is an accidental-tracking safeguard, not an access-control mechanism; never force-add the directory, and check staged changes before committing. A separate branch or folder in a public repository does not make its contents private.

Public contributions should continue to follow `CONTRIBUTING.md`, `SECURITY.md`, and the repository's existing public documentation. Do not change repository visibility or publish internal material without maintainer authorization.
