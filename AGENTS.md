# Working on namecheap-ddns

## Tests

- Prefer high-level integration tests for new behavior. Run the actual CLI against a loopback server with fake credentials. Check observable results such as requests, output and exit status.
- Keep unit tests few and focused. Use them for cases that are difficult to exercise reliably through the CLI, such as clock arithmetic and platform-specific network errors.
- Apply this guidance to tests you add. Leave unrelated existing tests alone.

## Review before merging

1. Run the `comprehensive-review` skill on the full pull request diff, including its security review.
2. Comment `@codex review` on the GitHub pull request and wait for a completed review. A pending reaction or silence is not a clean review.
3. Verify findings from both reviews and fix every real issue. After changes, rerun the tests and both reviews on the latest commit. Repeat until both reviews have no outstanding findings and CI passes.
4. If `PUBLISHING.md` exists, follow its instructions for recording the review and verifying publication.
