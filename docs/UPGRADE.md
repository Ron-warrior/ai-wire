# Upgrade an app to a new ai-wire tag

A kit pin is one tag everywhere. `kit-check` fails when the pinned tag is
unknown, or when it is on an older major.minor line than the newest kit tag.

## One command

From an ai-wire checkout, run:

```sh
tools/kit-upgrade.sh <app-repo> [target-tag]
tools/kit-upgrade.sh --check <app-repo> [target-tag]
```

It updates the `Cargo.toml` tag, the matching `Cargo.lock` tag and commit, any
`scripts/kit-pin.sh` default, ai-wire workflow callers when present, and the
README Kits line, then prints a unified diff. The manual steps below remain for
reviewing or fixing a pin by hand.

## Three steps

1. Change the `ai-wire` dependency tag in `Cargo.toml` to the new tag, then run
   `cargo update -p ai-wire` so `Cargo.lock` pins the same tag.
2. Set the same tag in `.github/workflows/kit-check.yml`:
   `uses: Ron-warrior/ai-wire/.github/workflows/kit-check.yml@<new tag>`
   and `kit_ref: <new tag>`. Set the same tag in
   `.github/workflows/release-sync.yml` where it pins a kit ref. Run
   `bash scripts/kit-pin.sh`; it must print `ai-wire <new tag>`.
3. Commit on a branch, push, and open a pull request. Confirm `Kit check`,
   `Release sync guard`, and the app build workflow are green.

## Check the app still builds after the move

Run the app's locked tests and the Android APK build workflow on the new
commit:

```bash
cargo test --locked
```

The build log must name the new kit tag (or its commit) and the checked-out app
commit. If `kit-check` says the pin is unknown or far behind the newest kit tag,
fix the pin. Do not bypass the check.
