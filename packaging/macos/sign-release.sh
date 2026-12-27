#!/bin/zsh
# Signs, notarizes and packages a release that the `release-build` workflow
# built unsigned on GitHub. Runs on the developer's Mac: the Developer ID
# certificate stays in the login keychain, and notarization uses the account
# that is signed in to Xcode (Settings > Accounts), so it needs no password
# and no API key. Nothing secret is sent to GitHub.
#
# Xcode notarizes apps only: the app inside a DMG is notarized and stapled,
# the DMG around it is signed. An installer package would need notarytool, so
# it is built only if a notary profile and the installer certificate exist.
#
#   packaging/macos/sign-release.sh 0.12.0            # newest run for tag v0.12.0
#   packaging/macos/sign-release.sh 0.12.0 <run-id>   # a specific run
#
# TRACR_TEST_ARTIFACT=<name> signs a test build (e.g. from a pull request)
# without the tag check; its output is for checking only, never for upload.
#
# Output in dist/: the three DMGs, the CLI tar.gz and, if possible, the
# universal PKG, then checks, a personal-data scan and checksums. Upload stays
# a manual step (docs/release.md §6).
set -euo pipefail

V=${1:?version, e.g. 0.12.0}
RUN=${2:-}
APP_ID=${TRACR_APP_IDENTITY:-"Developer ID Application: Sven Friedemann Conrad (T9CA6D7T8N)"}
PKG_ID=${TRACR_PKG_IDENTITY:-"Developer ID Installer: Sven Friedemann Conrad (T9CA6D7T8N)"}
PROFILE=${TRACR_NOTARY_PROFILE:-tracr-notary}   # for the PKG only
TEAM=${TRACR_TEAM:-T9CA6D7T8N}

ROOT=$(git rev-parse --show-toplevel)
cd "$ROOT"
W=$(mktemp -d)
# The window layout of a DMG remembers the path of the image it was made in, so
# the images are made in a folder whose path says nothing about this Mac.
N=$(mktemp -d /private/tmp/tracr-release.XXXXXX)
trap 'rm -rf "$W" "$N"' EXIT

# 1. Fetch the unsigned build and check it belongs to the tag.
if [[ -z $RUN ]]; then
  RUN=$(gh run list --workflow release-build --branch "v$V" --status success --limit 1 --json databaseId -q '.[0].databaseId')
fi
[[ -n $RUN ]] || { echo "no successful release-build run for v$V"; exit 1; }
gh run download "$RUN" -n "${TRACR_TEST_ARTIFACT:-tracr-unsigned-v$V}" -D "$W/in"
(cd "$W/in" && shasum -a 256 -c SHA256SUMS)
if [[ -z ${TRACR_TEST_ARTIFACT:-} ]]; then
  [[ $(cat "$W/in/COMMIT") == $(git rev-parse "v$V^{commit}") ]] || { echo "artifact is not from v$V"; exit 1; }
fi

cat > "$W/upload.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>method</key><string>developer-id</string>
<key>destination</key><string>upload</string>
<key>signingStyle</key><string>manual</string>
<key>signingCertificate</key><string>Developer ID Application</string>
<key>teamID</key><string>$TEAM</string>
</dict></plist>
PLIST

archive_info() { # app → the Info.plist that makes a folder an Xcode archive
  local get=(/usr/libexec/PlistBuddy -c)
  cat <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>ArchiveVersion</key><integer>2</integer>
<key>CreationDate</key><date>$(date -u +%Y-%m-%dT%H:%M:%SZ)</date>
<key>Name</key><string>tracr</string>
<key>SchemeName</key><string>tracr</string>
<key>ApplicationProperties</key><dict>
<key>ApplicationPath</key><string>Applications/tracr.app</string>
<key>Architectures</key><array>$(for a in $(lipo -archs "$1/Contents/MacOS/tracr-desktop"); do echo "<string>$a</string>"; done)</array>
<key>CFBundleIdentifier</key><string>$($get 'Print CFBundleIdentifier' "$1/Contents/Info.plist")</string>
<key>CFBundleShortVersionString</key><string>$($get 'Print CFBundleShortVersionString' "$1/Contents/Info.plist")</string>
<key>CFBundleVersion</key><string>$($get 'Print CFBundleVersion' "$1/Contents/Info.plist")</string>
<key>SigningIdentity</key><string>$APP_ID</string>
<key>Team</key><string>$TEAM</string>
</dict></dict></plist>
PLIST
}

mkdir -p dist
typeset -A SUFFIX=(aarch64-apple-darwin aarch64 x86_64-apple-darwin x64 universal-apple-darwin universal)
TARGETS=(aarch64-apple-darwin x86_64-apple-darwin universal-apple-darwin)
for T in $TARGETS; do
  X="$W/$T/tracr.xcarchive"
  A="$X/Products/Applications/tracr.app"
  mkdir -p "$X/Products/Applications" && ditto -x -k "$W/in/tracr-$T.app.zip" "$X/Products/Applications"
  # 2. Sign inside out: the embedded CLI, then the app. Hardened runtime, timestamp.
  codesign --force --options runtime --timestamp -s "$APP_ID" "$A/Contents/MacOS/tracr"
  codesign --force --options runtime --timestamp --entitlements packaging/macos/tracr.entitlements -s "$APP_ID" "$A"
  codesign --verify --deep --strict "$A"
  # 3. Send the app to Apple's notary service with the Xcode account.
  archive_info "$A" > "$X/Info.plist"
  xcodebuild -exportArchive -archivePath "$X" -exportOptionsPlist "$W/upload.plist" -exportPath "$W/$T/upload" > "$W/$T/upload.log" 2>&1 \
    || { tail -20 "$W/$T/upload.log"; exit 1; }
  echo "uploaded $T"
done

for T in $TARGETS; do
  # 4. Fetch the notarized app. This fails until Apple is done.
  DEADLINE=$((SECONDS + 1800))
  until xcodebuild -exportNotarizedApp -archivePath "$W/$T/tracr.xcarchive" -exportPath "$W/$T/notarized" > "$W/$T/fetch.log" 2>&1; do
    if ((SECONDS > DEADLINE)) || grep -qiE 'invalid|rejected' "$W/$T/fetch.log"; then tail -20 "$W/$T/fetch.log"; exit 1; fi
    sleep 15
  done
  A="$W/$T/notarized/tracr.app"
  codesign --verify --deep --strict "$A"
  xcrun stapler validate "$A" | tail -1
  # Without this entitlement macOS refuses the jump to a terminal tab without asking the user.
  codesign -d --entitlements - --xml "$A" 2>/dev/null | grep -q com.apple.security.automation.apple-events \
    || { echo "$T: the notarized app lost its entitlement"; exit 1; }
  # The DMG with the same window layout as tauri.conf.json (bundle.macOS.dmg).
  D="$N/tracr-$V-${SUFFIX[$T]}.dmg"
  mkdir -p "$W/$T/src" && ditto "$A" "$W/$T/src/tracr.app"
  bash packaging/macos/create-dmg/bundle_dmg.sh --volname tracr --volicon "$A/Contents/Resources/icon.icns" \
    --background apps/desktop/src-tauri/dmg/background.tiff --window-size 720 470 --icon-size 128 \
    --icon tracr.app 190 240 --hide-extension tracr.app --app-drop-link 530 240 "$D" "$W/$T/src" >/dev/null
  codesign --force --timestamp -s "$APP_ID" "$D"
  mv -f "$D" dist/
done

# 5. The installer package (universal app; postinstall links /usr/local/bin/tracr).
if security find-identity -v | grep -qF "$PKG_ID" && xcrun notarytool history --keychain-profile "$PROFILE" >/dev/null 2>&1; then
  P=$W/pkg; mkdir -p $P/root/Applications
  ditto "$W/universal-apple-darwin/notarized/tracr.app" $P/root/Applications/tracr.app
  pkgbuild --analyze --root $P/root $P/comp.plist >/dev/null
  plutil -replace 0.BundleIsRelocatable -bool false $P/comp.plist
  pkgbuild --root $P/root --component-plist $P/comp.plist --scripts apps/desktop/src-tauri/pkg --ownership recommended \
    --identifier app.tracr.desktop.pkg --version "$V" --install-location / $P/tracr-component.pkg >/dev/null
  productbuild --distribution apps/desktop/src-tauri/pkg/distribution.xml --resources apps/desktop/src-tauri/pkg/resources \
    --package-path $P --timestamp --sign "$PKG_ID" "dist/tracr-$V-universal.pkg" >/dev/null
  xcrun notarytool submit "dist/tracr-$V-universal.pkg" --keychain-profile "$PROFILE" --wait | grep -E "^  status:"
  xcrun stapler staple "dist/tracr-$V-universal.pkg" | tail -1
  spctl --assess --type install -v "dist/tracr-$V-universal.pkg" 2>&1 | head -1
else
  echo "no PKG: it needs the certificate \"$PKG_ID\" and the notary profile $PROFILE"
fi

# 6. The command line tool alone (ad-hoc signed: lipo drops the linker signature).
C="tracr-$V-universal-apple-darwin"
mkdir -p "$W/$C" && cp "$W/in/tracr-cli-universal" "$W/$C/tracr" && chmod 755 "$W/$C/tracr"
codesign --force -s - "$W/$C/tracr"
tar --uid 0 --gid 0 --uname root --gname wheel -C "$W" -czf "dist/$C.tar.gz" "$C"   # no local user name in the archive

# 7. Checks: each DMG is signed, and the app inside it is what Gatekeeper accepts.
echo "== checks"
M=$W/mnt
for T in $TARGETS; do
  D="dist/tracr-$V-${SUFFIX[$T]}.dmg"
  codesign --verify --strict "$D"
  hdiutil attach -nobrowse -readonly -mountpoint $M "$D" >/dev/null
  echo "$D: $(lipo -archs $M/tracr.app/Contents/MacOS/tracr-desktop)"
  xcrun stapler validate $M/tracr.app | tail -1
  spctl --assess --type execute -v $M/tracr.app 2>&1 | tail -1
  if LC_ALL=C tr -d '\000' < $M/.DS_Store | LC_ALL=C grep -aqiE "$(id -un)|Users|/var/folders"; then echo "private path in the window layout of $D"; hdiutil detach $M >/dev/null; exit 1; fi
  [[ $T == universal-apple-darwin ]] || hdiutil detach $M >/dev/null
done
$M/tracr.app/Contents/MacOS/tracr --version

# 8. Personal data: no home path, user name or e-mail in any binary.
echo "== personal-data scan (counts must be 0)"
for f in $M/tracr.app/Contents/MacOS/* "$W/$C/tracr"; do
  # The public domain tracr.<owner>.com is expected and not counted.
  echo "$(basename $f): $(strings -a "$f" | grep -iE "/Users/|$(id -un)|@web\.de" | grep -viE "tracr\.$(id -un)\.com" | grep -c . || true)"
done
hdiutil detach $M >/dev/null

shasum -a 256 dist/tracr-$V-*
stat -f "%z %N" dist/tracr-$V-*
openssl dgst -rmd160 "dist/$C.tar.gz"
echo SIGN-RELEASE-DONE
