---
paths:
  - ".github/**"
---

# Rules for CI workflows and GitHub configuration

Read `docs/04-quality.md` → "CI" and ADR-0022 first.

- **Allowed actions only.** `ci.yml` may use `actions/checkout` and
  `actions/cache`; `codeql.yml` may use `actions/checkout` and
  `github/codeql-action/init` and `analyze`; `pages.yml` may use
  `actions/checkout`, `actions/cache`, `actions/upload-pages-artifact` and
  `actions/deploy-pages` (ADR-0030); `release.yml` may use
  `actions/checkout` (ADR-0076). Another action, or a new
  workflow, needs ADR-0022's table extended first (and its row in
  `WORKFLOWS`, `xtask/src/workflows.rs`): ask the user.
- **Pin by commit SHA.** Every `uses:` names a full 40-hex commit SHA, with
  the release tag in a comment on the same line:
  `uses: actions/checkout@<sha> # v7.0.1`. Look it up with
  `git ls-remote --tags https://github.com/<owner>/<repo> 'refs/tags/vX.Y.Z' 'refs/tags/vX.Y.Z^{}'`,
  and use the peeled `^{}` SHA when the tag is annotated. If you cannot look
  it up in this session, write `# TODO(pin): <action>@<tag>` and say so.
- **Least privilege.** Top-level `permissions:` is `{}` or
  `contents: read`. A job gets `write` only where ADR-0022's table says
  (today, CodeQL's analysis job: `security-events`; `pages.yml`'s deploy
  job: `pages` and `id-token`, ADR-0030). No job of `release.yml` writes:
  it publishes with `CARGO_REGISTRY_TOKEN`, from the `crates-io`
  environment, which only `cargo publish --no-verify` gets; the job that
  builds the crates has no secret (ADR-0076).
- **Never** `pull_request_target`, and every `actions/checkout` sets
  `persist-credentials: false`.
- **No untrusted input in scripts.** Never expand `${{ github.event.* }}`,
  a branch name or a pull request's title inside a `run:` script; pass it
  through `env:` and quote it.
- **Commands stay paused.** Every `run:` step that reads or prints
  anything from the checkout (files, history, names) or runs the
  repository's code (today `ci.yml`'s toolchain, gate and fuzz-smoke
  steps, `pages.yml`'s toolchain and build steps, and every step of
  `release.yml` but its checkouts) runs its
  commands between `::stop-commands::<token>` and `::<token>::`, after
  `exec 2>&1` (`docs/04-quality.md` → "CI"). The step makes the token
  fresh, in a variable it unsets first and never exports, and fails
  before running anything unless it is 32 lowercase hex digits. Keep that
  when editing those steps, and do the same in a new one.
- **Checkout values go to one command.** A value read from the
  repository, such as `pages.yml`'s commit subject from `git log`, is set
  inline for the one command that needs it, never written to
  `$GITHUB_ENV` or `$GITHUB_OUTPUT`.
- **One key a line.** `cargo xtask workflows` reads lines, not
  YAML, so it fails what it cannot read that way: a flow mapping other
  than `{}`, a quoted value or flow collection over several lines, an
  alias or anchor as a value, a tag or anchor before a key it reads, an
  explicit `? ` key, a line break other than LF or CR LF, and a second
  YAML document (`docs/04-quality.md` → "`workflows`"). Write block style,
  one key a line.
- **Offline cargo.** Cargo steps run with `CARGO_NET_OFFLINE: "true"`, or
  `--offline`; the workspace has no third-party crates to fetch. The one
  exception is `release.yml`'s `cargo publish`, which uploads to crates.io
  and reads its index (ADR-0076).
- **Secrets** live only in GitHub's secret storage. Docs name them, never
  their values, and no step prints one.
- **Dependabot** updates `github-actions` only; there is no `cargo` entry
  (ADR-0022).
- **Templates:** keep `pull_request_template.md` and `ISSUE_TEMPLATE/` in
  line with `CONTRIBUTING.md` and `SECURITY.md`.
- **After editing,** parse the YAML (and say how), and run
  `cargo xtask workflows`.
