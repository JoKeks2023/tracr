# Releasing tracr

Releases are split between GitHub and the developer's Mac:
- **GitHub builds.** The `release-build` workflow (`.github/workflows/release-build.yml`) compiles everything unsigned when a `v*` tag is pushed.
- **The Mac signs.** `packaging/macos/sign-release.sh` downloads that build, signs it with the Developer ID certificate from the login keychain, notarizes the app with the account that is signed in to Xcode, and packages the DMGs and the CLI archive. No password and no API key is needed.

No certificate or API key is stored in GitHub. The upload, Homebrew and the website stay manual steps. The website is deployed by hand to Cloudflare.

## What a release contains

| File | Contents |
|---|---|
| `tracr-<version>-universal.dmg` | the desktop app (`tracr.app`) for Apple Silicon and Intel, with the `tracr` command line tool inside (`Contents/MacOS/tracr`). The app is signed, notarized and stapled; the DMG around it is signed only, because Xcode notarizes apps only. The main download on the website (`/download`) and what the Homebrew cask installs. |
| `tracr-<version>-aarch64.dmg`, `tracr-<version>-x64.dmg` | the same app for one architecture (smaller), at `/download/apple-silicon` and `/download/intel` |
| `tracr-<version>-universal.pkg` | an installer for the universal app (`/Applications/tracr.app`) that also links `/usr/local/bin/tracr` to the command line tool inside (`apps/desktop/src-tauri/pkg/postinstall`). Signed with the Developer ID Installer certificate, notarized, stapled. At `/download/pkg`. Optional: built only if that certificate and a notary profile exist. |
| `tracr-<version>-universal-apple-darwin.tar.gz` | the command line tool alone (universal), for `brew install tracr-cli` |

## One-time setup

- Developer ID Application certificate in the login keychain (`security find-identity -v -p codesigning`).
- An Apple account of the team in Xcode (Settings > Accounts). `sign-release.sh` uses it for the notarization.
- Only for the PKG and for the fallback below: an App Store Connect **team** API key (role Developer), the `.p8` kept outside the repo (`~/.appstoreconnect/private_keys/`, mode 600), plus its key ID and issuer ID.
- Only for the PKG and for the fallback below: a notary profile, `xcrun notarytool store-credentials tracr-notary --key <p8> --key-id <id> --issuer <uuid>`.
- The terminal app that runs the build may control Finder (System Settings, Privacy & Security, Automation). The DMG window is laid out through Finder; without the permission `bundle_dmg.sh` fails with `-1712`.

## Checklist

Replace `0.9.2` below. Needs at least 8 GB free disk (`df -h /`).

**1. Version and checks**
- Set the version in the workspace `Cargo.toml`, the crates' path dependencies, `apps/desktop/package.json`, `apps/desktop/src-tauri/tauri.conf.json` and the `pkg-ref version` in `apps/desktop/src-tauri/pkg/distribution.xml`, then `cargo update --workspace --offline`.
- `cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace && pnpm --dir apps/desktop typecheck`
- Commit and push to `main`.

**2. Build on GitHub, sign on the Mac** (default)
```sh
git tag -a v0.9.2 -m "tracr 0.9.2" && git push origin v0.9.2        # starts release-build (~15 min)
gh run watch $(gh run list --workflow release-build --branch v0.9.2 --limit 1 --json databaseId -q '.[0].databaseId')
packaging/macos/sign-release.sh 0.9.2
```
The script runs these steps:
1. It checks the artifact's checksums and that it was built from the tag.
2. It signs inside out: the embedded CLI first, then the app, each with the hardened runtime and a timestamp.
3. It packs each app into an Xcode archive, uploads it with `xcodebuild -exportArchive` and fetches the notarized, stapled app with `-exportNotarizedApp`.
4. It builds each DMG with the window layout from `tauri.conf.json`, using the vendored create-dmg in `packaging/macos/create-dmg/`. It then signs the DMG. The image is made in a neutral folder, because the window layout remembers its path.
5. It builds the PKG if it can (§5b, the same commands) and the CLI archive, with neutral file owners.
6. It checks the app inside each DMG, scans the binaries and the DMG window layouts for personal data, and prints the SHA-256, sizes and RIPEMD-160 needed for §7–8.

The output lands in `dist/`. Continue with §6 below, without creating the tag again: it already exists.

A pull request that changes the workflow or `packaging/macos/` test-builds it. To check such a build, run `TRACR_TEST_ARTIFACT=tracr-unsigned-test-<sha> packaging/macos/sign-release.sh <version> <run id>`. It skips the tag check, and its output is never uploaded.

Steps 2–5b below are the **fallback**: building everything on the Mac.

**2 (fallback). Build locally** (the CLI first, because the app embeds it as a sidecar; Tauri expects one sidecar per target triple)
```sh
rustup target add x86_64-apple-darwin          # once
for T in aarch64-apple-darwin x86_64-apple-darwin; do cargo build --release --locked -p tracr-cli --target $T; done
mkdir -p apps/desktop/src-tauri/binaries
cp target/aarch64-apple-darwin/release/tracr apps/desktop/src-tauri/binaries/tracr-aarch64-apple-darwin
cp target/x86_64-apple-darwin/release/tracr  apps/desktop/src-tauri/binaries/tracr-x86_64-apple-darwin
lipo -create target/aarch64-apple-darwin/release/tracr target/x86_64-apple-darwin/release/tracr \
  -output apps/desktop/src-tauri/binaries/tracr-universal-apple-darwin
cd apps/desktop
for T in aarch64-apple-darwin x86_64-apple-darwin universal-apple-darwin; do
  APPLE_SIGNING_IDENTITY="Developer ID Application: Name (TEAMID)" \
  APPLE_API_KEY=<key id> APPLE_API_ISSUER=<issuer id> \
  APPLE_API_KEY_PATH=$HOME/.appstoreconnect/private_keys/AuthKey_<key id>.p8 \
    pnpm tauri build --target $T --config src-tauri/tauri.release.conf.json
done
```
`tauri.release.conf.json` adds the embedded CLI and the `dmg` target; the normal config does not, so `cargo test`, CI and `pnpm tauri dev` need no sidecar file. With the three `APPLE_API_*` variables Tauri notarizes and staples each app before it builds its DMG. Run each build in one go: if you run it again with `--bundles dmg` and without those variables, the app is re-signed and the notarization ticket is lost. The DMGs land in `target/<triple>/release/bundle/dmg/` as `tracr_<version>_aarch64.dmg`, `_x64.dmg` and `_universal.dmg`.

**3. Notarize the DMGs**
```sh
for pair in aarch64-apple-darwin:aarch64 x86_64-apple-darwin:x64 universal-apple-darwin:universal; do
  D=target/${pair%%:*}/release/bundle/dmg/tracr_0.9.2_${pair##*:}.dmg
  xcrun notarytool submit $D --keychain-profile tracr-notary --wait
  xcrun stapler staple $D
done
```

**4. Check** (for each DMG; `$D` as above)
```sh
xcrun stapler validate $D
spctl --assess --type open --context context:primary-signature -v $D     # Notarized Developer ID
hdiutil attach -nobrowse -readonly -mountpoint /tmp/tracr-dmg-check $D
spctl --assess --type execute -v /tmp/tracr-dmg-check/tracr.app          # Notarized Developer ID
lipo -archs /tmp/tracr-dmg-check/tracr.app/Contents/MacOS/tracr-desktop   # arm64 | x86_64 | x86_64 arm64
/tmp/tracr-dmg-check/tracr.app/Contents/MacOS/tracr --version             # arm64 and universal only, unless Rosetta is installed
hdiutil detach /tmp/tracr-dmg-check
```
Then open one DMG in Finder (background, icon positions) and start the app from it. An Intel build cannot be run on an Apple Silicon Mac without Rosetta; without it the Intel DMG is only checked statically (signature, notarization, architecture).

**5. Package**
```sh
mkdir -p dist/tracr-0.9.2-universal-apple-darwin
cp target/aarch64-apple-darwin/release/bundle/dmg/tracr_0.9.2_aarch64.dmg   dist/tracr-0.9.2-aarch64.dmg
cp target/x86_64-apple-darwin/release/bundle/dmg/tracr_0.9.2_x64.dmg        dist/tracr-0.9.2-x64.dmg
cp target/universal-apple-darwin/release/bundle/dmg/tracr_0.9.2_universal.dmg dist/tracr-0.9.2-universal.dmg
cp apps/desktop/src-tauri/binaries/tracr-universal-apple-darwin dist/tracr-0.9.2-universal-apple-darwin/tracr
codesign --force -s - dist/tracr-0.9.2-universal-apple-darwin/tracr   # lipo drops the linker signature
tar -C dist -czf dist/tracr-0.9.2-universal-apple-darwin.tar.gz tracr-0.9.2-universal-apple-darwin
shasum -a 256 dist/*.dmg dist/*.tar.gz
```

**5b. Installer package** (needs the *Developer ID Installer* certificate in the login keychain)
```sh
W=$(mktemp -d); mkdir -p $W/root/Applications
ditto target/universal-apple-darwin/release/bundle/macos/tracr.app $W/root/Applications/tracr.app   # the stapled app
pkgbuild --analyze --root $W/root $W/comp.plist
plutil -replace 0.BundleIsRelocatable -bool false $W/comp.plist
pkgbuild --root $W/root --component-plist $W/comp.plist --scripts apps/desktop/src-tauri/pkg \
  --ownership recommended --identifier app.tracr.desktop.pkg --version 0.9.2 --install-location / $W/tracr-component.pkg
productbuild --distribution apps/desktop/src-tauri/pkg/distribution.xml --resources apps/desktop/src-tauri/pkg/resources \
  --package-path $W --timestamp --sign "Developer ID Installer: Name (TEAMID)" dist/tracr-0.9.2-universal.pkg
xcrun notarytool submit dist/tracr-0.9.2-universal.pkg --keychain-profile tracr-notary --wait
xcrun stapler staple dist/tracr-0.9.2-universal.pkg
spctl --assess --type install -v dist/tracr-0.9.2-universal.pkg            # Notarized Developer ID
```
`apps/desktop/src-tauri/pkg/distribution.xml` carries the installer title, the welcome and conclusion pages (`resources/en.lproj`, `de.lproj`) and the background icons; set its `pkg-ref version` to the release version. The postinstall only runs as root during a real install. Test it on a spare machine or a throwaway account; uninstalling is manual (`sudo rm -rf /Applications/tracr.app /usr/local/bin/tracr && sudo pkgutil --forget app.tracr.desktop.pkg`). Opening the .pkg shows the installer pages without installing anything until you click through.

**6. GitHub Release** (pre-release while the major version is 0; notes are grouped by label, see `.github/release.yml`)
```sh
git tag -a v0.9.2 -m "tracr 0.9.2" && git push origin v0.9.2
gh release create v0.9.2 dist/*.dmg dist/*.pkg dist/*.tar.gz --prerelease --generate-notes --title "tracr 0.9.2"
```
A pre-release is not what `releases/latest` points to, so links use the explicit version.

**7. Homebrew.** The tap is its own repository, [`JoKeks2023/homebrew-tracr`](https://github.com/JoKeks2023/homebrew-tracr). In `Casks/tracr.rb` set `version` and the DMG checksum, in `Formula/tracr-cli.rb` set `version` and the tar.gz checksum (compare with `gh release download` first), commit and push there. The cask installs the app and links the embedded CLI via its `binary` stanza. The formula and the cask both provide `tracr`; Homebrew only warns and overwrites the link when both are installed, so install one of them.

**7b. MacPorts.** `packaging/macports/sysutils/tracr/Portfile` installs the prebuilt command line tool from the release archive. Set `version` and replace `rmd160`, `sha256` and `size` of `tracr-<version>-universal-apple-darwin.tar.gz` (`openssl dgst -rmd160`, `shasum -a 256`, `stat -f%z`). It is not part of the official ports tree yet; see `packaging/macports/README.md`.

**8. Website.** Three places carry release data:
- `site/public/_redirects`: the stable links `/download/universal`, `/pkg`, `/apple-silicon`, `/intel`, `/cli` go to the files of the current release. Change the version in the five URLs.
- `site/public/en/download/index.html` and `de/download/index.html`: version, file names, sizes and SHA-256 per file (take them from `shasum -a 256 dist/*` and `ls -l dist`). `/download` itself is a small page that sends visitors to the English or German page.
- The version label on the home pages (`en/index.html`, `de/index.html`) and in the README.

Commit and push, then deploy to Cloudflare with `npx wrangler deploy` in `site/` and check `curl -sIL https://tracr.jorisconrad.com/download/universal` and the other four links.

**9. Check on a clean setup**
```sh
brew update && brew upgrade --cask tracr
tracr --version
spctl --assess --type execute -v /Applications/tracr.app
```
First install: `brew tap JoKeks2023/tracr && brew trust JoKeks2023/tracr`, then `brew install --cask tracr`.

## Not covered yet

Windows packaging, a stable "latest" download link (needs a non-pre-release), and notarizing the standalone command line tool (it is signed ad hoc only; the copy inside the app is signed and notarized with it).
