# Package ApplyDesk for macOS

The first target is Apple Silicon. Build on an arm64 Mac with Xcode's tools, a working Metal-capable environment for rendering, and the Rust toolchain in `rust-toolchain.toml`. Use a clean checkout of the intended release commit. The application version comes from Cargo.toml. Increase the numeric bundle build in the packaging script for each distributed update. Keep the bundle identifier `dev.applydesk.desktop` stable across updates.

## Build and check a local preview

```sh
cargo test --release --locked --features rune/tooling
cargo build --release --locked --features rune/tooling
scripts/package-macos.sh
(cd dist && shasum -a 256 -c ApplyDesk-*-macOS-arm64-preview.zip.sha256)
python3 scripts/test-macos-preview.py dist/ApplyDesk-*-macOS-arm64-preview.zip
```

Rune’s tooling feature enables the scripted first-run checks in the same optimized executable that goes into the ZIP. Use the filename for the intended version if several builds share the directory. The packager accepts an explicit path to the release executable or reads it from `CARGO_TARGET_DIR/release`. It stages one app with its icon, signs it ad hoc, verifies the extracted bundle, and writes the ZIP and a SHA-256 sidecar to `dist/`. The pull request workflow is configured to run the same preview checks with read-only repository access. The checksum identifies the exact archive from a build; signing timestamps and ZIP metadata can vary between builds.

## Make a Developer ID release

The distribution owner needs an active Apple Developer Program team, a valid **Developer ID Application** certificate with its matching private key available to codesign, and a working notarytool Keychain profile for that team. Use `security find-identity -v -p codesigning` to list public identity names. If only Apple Development identities appear, the team must first issue or install a Developer ID Application identity on its signing Mac. Use Xcode or Apple Developer to manage it. Create the notarytool profile interactively with `xcrun notarytool store-credentials ApplyDesk-Notary` and Apple's supported authentication. Store credentials in the signing Mac's Keychain. [Apple's notarization guide](https://developer.apple.com/documentation/security/notarizing-macos-software-before-distribution)

Once the owner has authorized submission of this specific build to Apple, run on that signing Mac:

```sh
export DEVELOPER_ID_APPLICATION='Developer ID Application: Your Legal Name (TEAMID)'
export NOTARY_PROFILE='ApplyDesk-Notary'
scripts/package-macos.sh --check-signing
scripts/package-macos.sh --notarize
```

The preflight checks the local signing identity and tools without uploading anything or opening Apple sign-in. It does not validate notary credentials. The second command signs the app with hardened runtime and a secure timestamp, submits a temporary ZIP and waits for Apple's decision. After acceptance, the script staples the ticket to the app, creates a new ZIP, extracts it, validates the staple, and runs Gatekeeper assessment. Only then does it place the final `*-notarized.zip` and checksum in `dist/`. Record Apple's submission ID and the final checksum. If the result is rejected or interrupted, look up the submission with `xcrun notarytool history --keychain-profile "$NOTARY_PROFILE"` and use `xcrun notarytool log SUBMISSION-ID --keychain-profile "$NOTARY_PROFILE"` before deciding whether to rebuild. [Apple's custom workflow](https://developer.apple.com/documentation/security/customizing-the-notarization-workflow)

## Verify the download in Finder

Use the exact candidate ZIP from a normal browser download on a separate clean Apple Silicon Mac or VM with standard Gatekeeper settings. Compare the checksum to the final build. Double-click the ZIP, drag **ApplyDesk** to **Applications**, then open it from Applications. Verify the icon, standard first-open prompt, and welcome screen with no developer tools installed. Quit and launch again offline to exercise the stapled ticket. Record both OS version and architecture. Install over an earlier version in a separate test account and verify an existing board, evidence and follow-up survive.

If macOS blocks the candidate, record the exact prompt and stop the release. Recheck the identity, stapled ticket, and archive on the signing machine. Complete the [first-run acceptance checklist](first-run.md) before describing onboarding or a connection as verified. In the native app, paste the copied packet and follow-up into TextEdit and compare their contents with the reviewed role. The scripted bundle test uses Rune’s headless UI, which has no system pasteboard host. Distribution to users is a separate owner decision.
