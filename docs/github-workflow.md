# Annotai on GitHub

The remote is https://github.com/MarisaMagic/Annotai. Two independent branch histories:

| Remote branch | Contents | Local checkout |
| --- | --- | --- |
| `annotai/dev` (default) | Windows bootstrap, launch scripts and documentation | Repository root |
| `annotai/source` | OpenCode v2.6.4 and Annotai desktop changes | `opencode/` submodule |

There is currently no `main` or plain `dev` branch. The source starts detached
after a fresh recursive clone: the submodule records an exact source commit.

## Clone and set up

```powershell
git clone --recurse-submodules --branch annotai/dev https://github.com/MarisaMagic/Annotai.git
cd Annotai
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/setup.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/build.ps1
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/create-shortcut.ps1
```

Without `--recurse-submodules`, `setup.ps1` initializes the recorded submodule.
Alternatively run `git submodule update --init -- opencode`.

Toolchains, native binaries, caches, credentials, sessions, model settings,
databases and screenshots are excluded from Git. Prepare them on each machine;
see the root README for build prerequisites and isolation details.

## Commit and push desktop changes

The initial source checkout keeps the local name `annotai/dev`, tracking
`origin/annotai/source`. A fresh recursive clone starts detached. Before editing:

```powershell
git -C opencode switch -c annotai/dev --track origin/annotai/source
```

If the branch exists, just switch to it. Review and stage the relevant source
paths before committing. Push source first, then record it in the parent:

```powershell
git -C opencode commit -m "feat(desktop): describe the change"
git -C opencode push origin HEAD:refs/heads/annotai/source
git add opencode
git commit -m "chore(source): record updated Annotai desktop"
git push origin annotai/dev
```

The explicit source destination matters: local and remote branch names differ.
Do not push source to `annotai/dev` (the bootstrap history). The source's
`upstream` remote is official OpenCode; do not publish Annotai changes there.
Pushing source first ensures the parent's submodule commit is fetchable.

## Update an existing checkout

Commit or preserve local changes first, then:

```powershell
git pull --ff-only
git submodule update --init -- opencode
```

The source may become detached again. Switch to your development branch before
making source commits. Do not routinely use `git submodule update --remote`:
it selects the branch tip instead of the version pinned by the bootstrap commit.
GitHub's ZIP of `annotai/dev` omits submodule source; use a recursive Git clone.

## Branding

Original Annotai SVG, multi-size Windows ICO and light/dark pixel wordmarks are
in `packages/desktop/apps/desktop/assets/annotai/`. New-session rendering,
startup outlines and the interactive pin board use Annotai geometry; the small
creature's entry is the dot of the final `i`.

The desktop shortcut targets `Start-Annotai.cmd`, preserving the private launch
environment. The custom icon belongs to `Annotai.lnk` and the compiled app;
Windows gives the `.cmd` file itself the command-script icon.
