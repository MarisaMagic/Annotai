# Annotai implementation ledger

Authority: user-approved architecture in this conversation; implement an independent OpenCode v2.6.4 desktop development environment, not annotation features.

## Constraints

- Preserve the existing OpenCode installation, command resolution, global configuration and running service.
- Pin upstream to v2.6.4, commit a448ad5c1c124f63b3395a2099a9f19269282247.
- Keep credentials, databases, caches and downloaded tools out of Git.
- Fail closed: never fall back to the official backend.
- Application/data isolation, not an operating-system security sandbox.
- User explicitly authorized installation of MSVC C++ Build Tools and Windows SDK.

## Tasks

1. Source and baseline: complete (official Git clone, exact commit verified, annotai/dev branch).
2. Project-local tools and system build prerequisites: complete (private Rust 1.99.1 / Bun 1.4.4 / PowerShell 7.7.1, MSVC and Windows SDK installed).
3. Private environment, launcher, lifecycle and checks: implemented; runtime verification passed, review pending.
4. Compile and run the native desktop: in progress (first locked dev-fast build launched).
5. Isolation acceptance, documentation and whole-change review: pending.

## Decisions and evidence

- Ruling: use a dedicated fresh clone on annotai/dev, not an additional Git worktree — the approved plan explicitly places this new project here and there is no existing branch to protect — cost if wrong: relocate the checkout later.
- Ruling: keep deployment tooling in a small outer repository and upstream source in opencode/ with its own repository — preserves upstream history and separates runtime artifacts — cost if wrong: two repositories to maintain.
- Pre-flight: tasks 2–4 share tool versions and paths; derive the Rust toolchain from the pinned source and use absolute private executable paths. Task 5 must verify runtime behavior, not merely source text.
- Initial baseline: official CLI 2.6.4; official service http://127.0.0.1:28894; Bun 1.4.2; cargo/rustc/pwsh absent from PATH; vswhere reports no installed VS products.
- Task 3 preliminary verification: tests/isolation.tests.ps1 observed RED before isolation module existed, then GREEN (21 checks), including a real child process with private home, environment and Windows argument escaping. Windows Path case sensitivity in EnvironmentVariables was normalized through a case-insensitive hashtable.
- Source download: first shallow clone failed with HTTP transfer timeout/early EOF. Retry uses HTTP/1.1 and blob filtering to reduce transfer size, without changing global Git configuration.
- Ruling: Git smart-protocol downloads failed twice; use GitHub's official codeload tag archive as a bootstrap, and preserve a clear distinction between an archive-initialized repository and verified upstream commit ancestry — cost if wrong: fetching original history remains outstanding.
- Ruling: bootstrap the private backend with a byte-for-byte copy of the already-installed desktop's 2.6.4 CLI while verified release downloads proceed — avoids blocking runtime verification on GitHub transfer; the original file is only read — cost if wrong: trust in the existing installation until the release archive is verified.
- System build prerequisites installed: D:\BuildTools\Annotai (MSVC 14.44.35207), Windows SDK 10.0.26100.0 under D:\Windows Kits\10. vswhere confirms the C++ component.
- Task 3 live evidence: private CLI actual debug paths all point under .runtime, backend 127.0.0.1:28994 owned by the private executable; unauthenticated request rejected with 401. Official service registration/config hashes and command resolution unchanged.
- Task 3 live first-run acceptance: empty sessions; zero user Skills, user plugins or connected integrations; configuration discovery contains only private paths; disposable session create/list/read/delete passed without a model request. OpenCode built-in skill:// skills and source.type=builtin plugins are retained as intended.
- Whole-change review identified lifecycle races and source-bootstrap/preservation gaps. Fixed: per-root named mutex serializes start/stop; launch identity scopes old desktop cleanup; process spawn and state publication are exception-safe; state directory DACL is secured before writing credentials; proxy URLs with credentials/query/fragment are not inherited; setup creates an explicit official baseline and full acceptance requires it.
- Final lifecycle regression: tests/lifecycle-acceptance.ps1 observed failure before fixes, then passed concurrent launch (exactly one authenticated backend), old-launch cleanup preserving a new backend, and owned backend shutdown. Private processes stopped at end; official service remained at 28894.
- Proxy credential regression: observed RED then GREEN. Isolation suite now 26 checks. A parallel double invocation exposed a hardcoded test port collision; test-only held port now randomized.
- Network blocker: direct GitHub and Rust HTTPS connections timed out. User enabled Clash Verge; loopback proxy 127.0.0.1:7897 is now listening and a proxied GitHub request returned 200. Use proxy only in download/build child processes, no persistent Git configuration.
- Source recovered through proxied Git clone; HEAD verified as a448ad5c1c124f63b3395a2099a9f19269282247. Archive bootstrap is not used. Repository branch annotai/dev follows the explicitly approved plan (overrides upstream generic no-slash convention); remote renamed upstream.
- Private PowerShell 7.7.1 and Bun 1.4.4 installed and executed. Bun archive verified against official release SHASUMS256 (cd2c0f...d864a5), also pinned in setup.
- Private Rust rustc/cargo 1.99.1 installed with CARGO_HOME and RUSTUP_HOME under .tools, --no-modify-path. Verified OpenCode release archive SHA256 7c4144...d7b760 downloaded. Prerequisite doctor passes all six checks. Locked dev-fast desktop compilation runs with packages/desktop as cwd and isolated child environment.
- Ruling: local source confirms Rune desktop plugin secrets use fixed Windows Credential Manager names, not data-directory identity. Set RUNE_CREDENTIALS=memory to prevent shared-keyring access (regression observed RED); cost: desktop plugin Secret Store values are ephemeral until a dedicated persistent namespace is implemented. Backend model authentication remains private and persistent.
- Verified-release CLI differs from the desktop-bundled binary despite matching version. Replaced only .runtime/bin/opencode.exe from the SHA256-verified release archive; installer now compares executable contents and refuses replacement while a private backend is recorded. Initial runtime smoke will be repeated against this artifact.
- Ruling: remove the unused archive bootstrap now that official Git cloning works — avoids maintaining an unverified second provenance path and unborn-repository setup behavior — cost: future network outages require restoring Git access rather than archive fallback. Both source-review findings resolved by removal; existing checkout verifies pinned ancestry.
- Retested against verified-release CLI: PowerShell 7 start, 27-check isolation suite, loopback/auth/path validation, empty Skills/plugins/connections and session CRUD all passed. Cross-runtime DACL application uses DirectoryInfo.SetAccessControl on Windows PowerShell and FileSystemAclExtensions on PowerShell 7; Set-Acl attempted to apply SACL and required unavailable SeSecurityPrivilege, so direct DACL-only APIs are used.
- Persistent User and Machine PATH hashes both unchanged after all tool installations.
- Final review disposition: all seven Important findings fixed; both Minor findings also addressed as small setup/security corrections. Archive findings eliminated by removing archive mode; setup doctor has a prerequisites-only mode. The fresh-context reviewer did not validate upstream flag semantics (source was unavailable then); local source now confirms --server/--no-local-server, rooted updater disablement and independent instance ID. No source modification required.
- Final lifecycle suite also forces a post-spawn state-publication failure by locking launcher.json.pending; no orphan private process or published state remains. Concurrent-start and old-launch cleanup checks pass on the verified-release CLI. Setup suite passes on Windows PowerShell 5.1 and PowerShell 7.7.1 (wrong-base checkout rejected; baseline capture idempotent).
- Ruling: system-wide organization policy is not bypassed. Private HOME/XDG isolates user discovery; explicit shared project configuration is still applied when that project is opened — consistent with same-account application/data isolation — cost if wrong: stronger sandboxing or project policy controls would be required.
