# T-0059 Sign and notarize with the Xcode account

- `packaging/macos/sign-release.sh` notarizes through the account signed in to Xcode. It needs no notary profile, password or API key.
- The app in each DMG is notarized and stapled; the DMG around it is signed only. Xcode cannot notarize a DMG or a PKG.
- The PKG is built only if the installer certificate and a notary profile exist. For 0.13.0 there is none.

## Found on the way
The window layout (`.DS_Store`) of a DMG contains the path of the folder it was built in, including the user name. The DMG of 0.12.0 checked here (Apple Silicon) has it. The earlier scan looked at the binaries only. Images are now made in a neutral folder, and the script stops if a layout contains a private path.

## Validation (2026-12-25)
- Full run for 0.13.0: three apps "Notarized Developer ID", stapled, right architectures; personal-data counts 0.
- The layout check finds the path in the 0.12.0 DMG and nothing in the three new ones. It was repaired after the full run (it had failed on non-text bytes) and then run on its own against the finished DMGs.
- Not verified: opening a DMG that came through a browser. `spctl --type open` calls a signed, not notarized DMG "Unnotarized Developer ID".
