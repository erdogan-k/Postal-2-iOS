# POSTAL 2 for iOS

An unofficial native iPhone and iPad port of POSTAL 2, built with Rust, Bevy and Metal.
This repository contains the port source code. Game data is not included.

[Download the latest iOS release](https://github.com/erdogan-k/Postal-2-iOS/releases/latest)

## Install

1. Download the unsigned IPA from Releases and install it using your preferred iOS sideloading method.
2. Open the app once. In Files, open **On My iPhone / Postal 2 / Postal2**.
3. Copy the game data from your own POSTAL 2 PC installation into that folder. Keep the original `System`, `Maps`, `Textures`, `Sounds`, `StaticMeshes`, `Animations`, `Music` and `KarmaData` directories.
4. Open the app again.

## Build

Run the **ios** workflow under GitHub Actions. It builds an unsigned ARM64 IPA on macOS and uploads it as the `postal2-ios-ipa` artifact.

## Repository layout

- `ios/` — iOS app, XcodeGen configuration, app icon and touch assets
- `crates/p2ios/` — iOS entry point
- `crates/` — shared Rust game and engine modules
- `.github/workflows/ios.yml` — iOS build workflow

## Troubleshooting

For crashes, include `game_log.txt` from the app's Files folder when reporting an issue.
The touch layout can be edited in `touch_layout.txt` in the same folder.

POSTAL 2 is a trademark of Running With Scissors. You must provide your own legally obtained game data.
