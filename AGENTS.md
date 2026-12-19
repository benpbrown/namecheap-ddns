# Working on namecheap-ddns

## Tests

- Prefer high-level integration tests for new behavior. Run the actual CLI against a loopback server with fake credentials. Check observable results such as requests, output and exit status.
- Keep unit tests few and focused. Use them for cases that are difficult to exercise reliably through the CLI, such as clock arithmetic and platform-specific network errors.
- Apply this guidance to tests you add. Leave unrelated existing tests alone.

## Review before merging

1. Run the `comprehensive-review` skill on the full pull request diff, including its security review.
2. Comment `@codex review` on the GitHub pull request and wait for a completed review. A pending reaction or silence is not a clean review.
3. Verify findings and fix every real issue. Repeat both reviews on each new head until both are clean. Keep review comments on the original PR.
4. If `PUBLISHING.md` exists, follow its instructions for the publication dry run, review sign-off and merge.

## After publication

For each new commit on public `master`, verify all six builds, tests, smoke checks and the release. Retry transient failures on the public run. For code or workflow failures, land a fix or revert through a new reviewed PR and verify the next public run.
