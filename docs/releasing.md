# Making a release

Installed copies of Aux check GitHub every 10 minutes. When a newer signed release is on
[this repository](https://github.com/rip-en/AuxPlayer/releases), they download it, install it in the
background, and restart once nothing is playing and the panel is closed.

You do not upload the `.exe` by hand. The release script builds it, signs it, and publishes it.

## Once, on this PC

1. Install [Rust](https://rustup.rs), Visual Studio Build Tools with **Desktop development with C++**,
   and the [GitHub CLI](https://cli.github.com). Sign in with `gh auth login`.
2. Keep the release key. It already lives outside the repository:
   - private key: `%USERPROFILE%\.auxplayer\release-key.wbk`
   - password for this Windows account: `%USERPROFILE%\.auxplayer\release-key.wbk.dpapi`

   Back both up, and the password (`app\scripts\new-release-key.ps1 -ShowPassword`). Without them,
   later updates cannot be signed, and installed copies will refuse them.

Do not commit the key. Do not generate a second key unless you are replacing a lost one; a new key
cannot update copies that still trust the old one.

## Each update

1. Make the change and try it:

   ```powershell
   cd app
   cargo build
   $env:AUX_PROFILE = "local"
   .\target\debug\auxplayer.exe
   ```

   A debug build never installs itself and never updates itself, so it can sit beside the copy you
   already use.

2. Raise the version in `app\Cargo.toml`. It must be higher than the last release: `0.8.0` then
   `0.8.1`, or `0.9.0` for a larger change. Then run `cargo test`, `cargo clippy`, and `npm test` in `app\e2e`.

3. Write what changed under a new heading in `CHANGELOG.md`.

4. Commit, then push `main` to GitHub.

5. Publish:

   ```powershell
   $notes = "$env:TEMP\aux-notes.md"
   # Paste the new changelog section into that file, then:
   powershell -ExecutionPolicy Bypass -File app\scripts\release.ps1 -NotesFile $notes
   ```

   The script runs `cargo test` and the end-to-end tests, then refuses uncommitted work, a version that is not higher, a dirty `main`, and a
   signature installed copies would not trust. If it stops halfway, run the same command again.

After it prints the release URL, installed copies pick the update up within about 10 minutes. To
check sooner, open **Settings** and click the version number.

## First install

The first copy of this fork has to be installed by hand from the
[latest release](https://github.com/rip-en/AuxPlayer/releases/latest). After that, later versions
arrive by themselves.

This fork uses the same install folder as original Aux
(`%LOCALAPPDATA%\Programs\AuxPlayer`). Running this fork's `.exe` replaces that copy. Original Aux
will not update itself into this fork, because it looks at a different GitHub repository and a
different signing key.
