# Public releases with private source — migration plan

Status: proposed; no visibility, Pages, release, workflow or licensing changes authorized by this document.

## Repository split

- Keep the existing Codex-Switch repository as the private development source after owner approval. Preserve branches, tags, issues, history, local build workflows, and collaborator access.
- Create a new, empty public Codex-Switch-Releases repository with its own clean history. Never fork, mirror, or copy Git objects from the development repository into it.
- Publish only reviewed static landing-page assets (HTML, CSS, JS, fonts and required notices), user-facing installation instructions, changelog, and signed or clearly labeled unsigned release binaries: installer EXE, standalone EXE, VSIX, SHA-256 manifest. Public GitHub source archives will then contain only the distribution repository's public files, not private application source.
- Private repository Releases require repository read access; public Pages alone does not make private release assets downloadable. Pages from private repositories depends on plan and configuration. Separate public distribution avoids that dependency.

## Safe sequence

1. Inventory all existing release links, tags, artifacts, public site assets, licenses, and third-party notices. Verify the right to redistribute. Existing Apache-2.0 grants for previously published versions are not revoked by making the repo private; retain applicable notices and comply with third-party licenses.
2. Create and configure the public release repository only with owner authorization. Copy an allowlisted set of public website files; do not copy the full docs directory or Git history. Remove links to private source files, commits, workflows and private release assets from the public landing page. Preserve user-facing information.
3. Transfer verified release binaries, manifests and public release notes. Do not upload source archives, PDBs, source maps, logs, environment files, private documentation or unreviewed build output. Inspect VSIX and installer contents for unwanted files; compiled software and JavaScript may still be reverse engineered.
4. Configure public Pages from the distribution repository; update download URLs and any custom domain or old URL migration plan. Verify anonymous access to Pages, release assets, checksums and installation instructions without a signed-in GitHub session.
5. Only after owner approval and successful public download checks, make the development repository private through GitHub Settings. Revalidate Pages and public release access, collaborator permissions, local remotes and automation. Existing public clones, forks, caches and already-published license rights cannot be recalled.
6. Optionally add an explicit, manually approved release publishing workflow later: build/test privately, stage allowlisted artifacts, verify checksums and contents, publish only reviewed binaries and public notes using a narrowly scoped credential stored as a secret. Do not expose private repository tokens in the public project. Avoid unnecessary Actions and do not trigger publication for ordinary commits.

## Acceptance

- Anonymous visitor can view the landing page and download the intended release binaries.
- Anonymous visitor cannot access private repository source, engineering documents or private CI artifacts.
- Public Git history and source archives contain only intended public distribution content.
- Public artifacts pass checksum and packaging checks; no embedded credentials or confidential documents.
- Owner can still build, develop and release from private repository.
- No claims that existing public copies are deleted or binaries cannot be reverse engineered.

References:
- https://docs.github.com/en/pages/getting-started-with-github-pages/configuring-a-publishing-source-for-your-github-pages-site
- https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases
- https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility
