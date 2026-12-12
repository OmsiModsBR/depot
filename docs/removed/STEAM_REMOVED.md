# Steam integration (`steamworks`): removed

Status: **removed** (decision of the four team members in #732, 2026-12-10).

## What was removed

- The `steamworks` crate (0.13.1) of `crates/omsi-app` and, with it, `steamworks-sys` and `paste`
  from `Cargo.lock`.
- `steam.rs` (domain and implementation), the `Steam` state of the app, its start before the game
  window was created and the `run_callbacks()` call every frame.
- The `steam()` function of `crates/omsi-app/build.rs`: the `cfg(steam)` switch, the `$ORIGIN`
  rpath on Linux and the copy of the Steam library next to the executable.
- `assets/steam_redist/`: the three libraries (`steam_api64.dll`, `libsteam_api.so`,
  `libsteam_api.dylib`), their README and `SHA256SUMS`.
- The copy of the libraries in the build scripts and in the release workflow template, and the CI
  step that checked their hashes (the `provenance` job now rejects any committed `.dll`, `.so`,
  `.dylib` or `.exe`).

The integration started the Steam client's API as the game with Steam app id 252530 (OMSI 2's own
app) and ran its callbacks. It set no status text of its own.

## What stays

Nothing about Steam that is not the integration: the search for an installed OMSI 2 in the Steam
libraries (`omsi-cfg`), the Steam Deck and gamescope window handling, and the 1280 x 800 size
named after the Steam Deck.

## Why

Depot removes what raises privacy and data-collection concerns. The Steam library was an external
binary that talked to a third-party service. Its origin, SDK version and redistribution terms
were never documented, and the Steamworks SDK is not MIT. It also made the executable require the
library at launch.

For the player: Steam no longer shows the session as playing, no longer counts it as OMSI 2
playtime and the Steam overlay is no longer available in the game. Nothing else changes.

## How to revert

There is deliberately no patch here: it would bring the three binary libraries back into the
repository. To bring the integration back, revert the commit that removed it
(`git revert` of the pull request that closes #732), after documenting the SDK version and the
redistribution terms in `docs/DEPENDENCY-PROVENANCE.md` and deciding on an app id of Depot's own.
