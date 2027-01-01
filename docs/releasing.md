# Releases

Releases require explicit user authorization. The latest stable release is
`v3.1.0`, targeting Music Assistant 2.11.1; the previous release is `v3.0.0`.
`v0.9.0` was the first as ma-tui. `v0.1.0-beta.2` was
published as local-matui before the rename, and `v0.1.0-beta.1` under that same
former name and withdrawn the same day; its tag and assets were deleted rather
than rewritten. MA-TUI is MIT licensed; include the root LICENSE in all new
packages alongside third-party notices. A prerelease tag must not be labeled as
a stable/latest release; a release that is one may be.

1. Update Cargo.toml/Cargo.lock, CHANGELOG.md and affected user/package docs on
   the feature branch. After changing the package version, use
   `cargo check --offline` to refresh the root lockfile entry before locked checks.
   Run `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`,
   `cargo test --all-targets --locked`, `python3 tests/packaging_build_input.py`,
   and `cargo build --release --locked`. Packaging fixtures must include every
   new staged asset, including desktop icons; Rust tests alone do not cover them.
2. Run the release binary through the demo, connected-controller and both settings
   PTY fixtures listed in README.md. Keep live-test authorization and known gaps
   explicit; fixture results do not demonstrate acoustic latency or multi-room sync.
3. Run `python3 packaging/arch/stage.py`, then the disposable Arch package
   verification command in packaging/arch/README.md. It must install, verify,
   exercise and uninstall the package successfully before publication.
   Build `python3 packaging/flatpak/build.py`, install the resulting bundle, and
   verify sandbox startup, PTY restoration, keyring round trip, theme access and
   the silent default-output fixture. See packaging/flatpak/README.md.
4. Commit and push the release preparation, review/merge the PR into main, and
   verify that the merged source tree equals the tested feature tree. Use a clean
   main checkout. For a GitHub-built release, wait for that exact main commit
   to pass CI and the advisory audit, then download its `ma-tui-release-build`
   artifact and extract its tarball into a private staging directory. Export
   `MA_TUI_CI_BUILD` to that directory, rerun package staging/build/verification
   with the downloaded executable, and run `python3 packaging/release.py`.
   The scripts validate CI commit/tree, version, lockfile, executable hash and
   compiler/runtime notice identity. BUILDINFO records the GitHub run and the
   actual compiler. Without that variable, a local `cargo build --release
   --locked` remains supported. The bundler checks binary/package identity.
5. Create and push an annotated `v<version>` tag at that main commit. Create a
   GitHub draft release with `--verify-tag`, adding `--prerelease --latest=false`
   for a beta and neither for a release that is not one. Upload only the
   versioned dist directory's six assets, and publish it once complete.
6. Download the hosted assets into a fresh directory, verify SHA256SUMS and the
   embedded executable version/hash, and confirm the tag, source commit, intended
   repository visibility and prerelease flag. Never claim signing or reproducible builds
   unless those checks were actually performed.
7. Only after the GitHub build and published assets pass verification, submit
   the corresponding Omapak recipe update using the checklist below. A GitHub
   release does not establish that Omapak's separate source build succeeds.

Artifacts include the native Linux archive, Arch package, Flatpak bundle, source archive,
BUILDINFO.json and SHA256SUMS. The binary archives include third-party notices
from the locked Cargo graph and Rust runtime. Personal configuration, tokens,
keyring data, media and `.tools/` must never enter release assets.

The Arch version removes Cargo's prerelease hyphen, which a release without one
does not have: `0.9.0` is used as is. The package is unsigned and no AUR or
distribution-repository publication is implied. No service is deployed. The
Flatpak application branch is `stable`; it was `beta` while the releases were,
and a ref is not upgraded across branches.

## Operational safeguards

- Keep the selected source commit fixed during final packaging. Preserve file
  modes when extracting the CI artifact, check its `SHA256SUMS` from the download
  directory, and keep `MA_TUI_CI_BUILD` set for every final packaging command.
  Do not mix locally built and CI-built executables or reuse verification records
  from an earlier bundle.
- Bundle replacement needs `flatpak install --user --reinstall <bundle>` on the
  tested host; ordinary install and `--or-update` rejected an existing app.
  Reinstallation can leave the old process running. Stop it before launching a
  replacement, and never launch two copies with the same local speaker identity.
- The standard Flatpak verifier touches a disposable Secret Service item and
  opens a silent real default-output stream. Follow repository safety rules and
  obtain explicit authorization for these actions and any playback interruption.
  Never read existing keyring items. No live Music Assistant connection is needed.
- Use full commit SHAs when selecting GitHub Actions runs. Watch the exact run
  through completion rather than assuming a successful push means a build passed.
  If the GitHub wrapper produces invalid JSON because a tool-manager shim writes
  setup messages to stdout, locate the real executable with `mise which gh` and
  invoke it directly; do not parse shim chatter as a run ID.
- Once published, do not move the release tag to fix an Omapak-only packaging
  problem. Correct the catalog recipe on its existing PR branch.

## Omapak source-build checklist

Omapak builds independently from source in
`outcrop-labs/omapak/apps/io.github.brdweb.MaTui/`. Updating only the Git tag is
not sufficient.

1. Inspect open MA-TUI PRs first. Use the existing `brdweb/omapak` fork and a
   release branch to open or update an upstream PR; direct upstream push is not
   available to this account. Identify superseded requests and close them when
   authorized rather than leaving competing updates open.
2. Pin the recipe to both the published tag and its full source commit. Update
   `metadata.yml`, AppStream release notes, required runtime/SDK, finish
   permissions, and desktop/icon installation commands together.
3. **Regenerate `cargo-sources.json` from that exact tag's `Cargo.lock` on every
   release.** Include every external dependency, not just host-platform crates.
   For registry crates, retain the exact name/version, archive URL and lockfile
   SHA-256, plus the matching `.cargo-checksum.json` source. Use `config.toml`
   for the Cargo source replacement. Check source-set and checksum equality;
   handle any non-registry dependencies explicitly rather than omitting them.
4. Materialize those sources in a fresh directory with the tagged application
   source and an isolated `CARGO_HOME`. Run `cargo --offline fetch --locked`,
   `cargo --offline build --release --locked`, and an offline demo smoke.
   A warm native Cargo cache must not conceal an incomplete vendor manifest.
5. Push to the PR branch and wait for Omapak's **real Flatpak `static-build`**
   check, then the separate **judge-report** workflow. Inspect the new report,
   not the stale failure comment. Fix any remaining build issue on the same PR.
6. Report build success, judge recommendation, and merge status separately.
   A passing build and an “accept” recommendation still require maintainer
   review/merge; an open PR is not a published catalog update.

The v1.1.0 update initially retained v0.9.3's 378-crate vendor list. Its offline
build failed on missing `zbus`; 24 dependencies were absent in total. Regenerating
all 402 external registry packages from the v1.1.0 lockfile fixed the build.
[PR #191](https://github.com/outcrop-labs/omapak/pull/191) then passed its real
Flatpak build and received an “accept” recommendation. This is why vendor
regeneration and upstream build/report verification are mandatory release steps.

## 3.1.0 publication (2027-01-01)

- Published [v3.1.0](https://github.com/brdweb/ma-tui/releases/tag/v3.1.0)
  as stable/latest at `2027-01-01T21:23:03Z`, with six assets: native archive,
  source archive, Arch package, Flatpak bundle, `BUILDINFO.json` and
  `SHA256SUMS`. The maintainer authorized GitHub release publication.
- The annotated tag resolves to `abe728643fa99d269cfb1a0c9f925053272fa5fc`,
  source tree `a6d5a27a18eb402806fc6c09268627cc6337ab65`, `Cargo.lock` SHA-256
  `4472a84af0dc69d7e1e628900c18af67f2f9311295b8fd45ae32acb351e05abb`.
  [Main CI run 53201076432](https://github.com/brdweb/ma-tui/actions/runs/53201076432)
  passed `Rust quality gates` and `RustSec advisory audit` and built the
  release artifact (`rustc 1.101.0 (4fe83d837 2026-12-22)`). Every package used
  that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA-256:
  `79badc6fc06bbabae6ea17ae014bbaf67873ce05750de55944584fd110915715`; minimum
  glibc `2.39`. It passed the password and token settings PTY fixtures on the
  host.
- The disposable `archlinux:base` container passed install, integrity, startup,
  PTY, HTTP fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package
  SHA-256 is `cf2ce052b03d46ee892ca010377209bb866785c0ab6c3f0a3547edc71f1e6de7`.
- The Flatpak (`packaging/flatpak/build.py` + `setsid -w python3
  packaging/flatpak/verify.py`, runtime `org.freedesktop.Platform/x86_64/26.08`)
  reached `FLATPAK VERIFIED` in the user installation (installed identity,
  sandbox, keyring round trip, PTY, controller fixtures, silent default-output
  audio). Bundle SHA-256:
  `45e950506d3184b8902b8048a8c83a4a4fe7a4c3f911f04d9fe4768f72a9a367`.
- After publication all six hosted assets were downloaded: every `SHA256SUMS`
  entry passed, the native and Arch executables matched the CI hash, the source
  archive's `Cargo.lock` matched with no `.git` or `.tools` entries, and the
  downloaded executable reported `ma-tui 3.1.0` and rendered its demo.
- Omapak: pending explicit maintainer request.
- Limits as in the release notes: audio verification used silent default-output
  checks; audible physical playback, latency, and multi-room synchronization were
  not separately verified for this release; packages are unsigned and
  `BUILDINFO.json` is not a reproducible-build attestation.

## 3.1.0 preparation (2027-01-01)

3.1.0 rebuilds the default layout to match `panes` with the large `Now Playing`
player and borderless `MA-TUI` badge on top, adds a composable custom layout
editor (`?` → Customize layout…), colors full provider source names across 122
built-in and community-catalog providers, groups search results into per-kind
panels, adds optional modal pop-ups (including Clear queue confirmation), adds
customizable `[keys]` with an interactive F2 Shortcuts tab, adds a daily GitHub
release check, fixes Music Assistant 2.11 transparent PNG artwork decoding via
`fmt=jpeg`, and updates `zbus` to `6.12.0` (`RUSTSEC-2026-0752`).

## 3.0.0 publication (2026-12-31)

- Published [v3.0.0](https://github.com/brdweb/ma-tui/releases/tag/v3.0.0)
  as stable/latest at `2026-12-31T19:39:57Z`, with six assets: native archive,
  source archive, Arch package, Flatpak bundle, `BUILDINFO.json` and
  `SHA256SUMS`. The maintainer authorized GitHub release publication.
- The annotated tag resolves to `e6e4457a34d48cc7caff2e6c047e7e0e4ff3a694`,
  source tree `501e72dd0d94bf63c4e949826260afca4857c41d`, `Cargo.lock` SHA-256
  `90c37287a4ac7aa8fc615a1909b65216cf67fc3ba5f3d63dd2298a070783c601`.
  [Main CI run 53026436883](https://github.com/brdweb/ma-tui/actions/runs/53026436883)
  passed `Rust quality gates` and `RustSec advisory audit` and built the
  release artifact (`rustc 1.101.0 (4fe83d837 2026-12-22)`). Every package used
  that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA-256:
  `53c173e644964effdce22f9771051467f32a7099964a39ba1968fda3b5d9bdb9`; minimum
  glibc `2.39`. It passed the password and token settings PTY fixtures on the
  host.
- The disposable `archlinux:base` container passed install, integrity, startup,
  PTY, HTTP fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package
  SHA-256 is `ebf56620beec9680f8ed5d177b439988c7e95f86d5f49d4ff90885c0f0c0e272`.
- The Flatpak (`packaging/flatpak/build.py` + `setsid -w python3
  packaging/flatpak/verify.py`, runtime `org.freedesktop.Platform/x86_64/26.08`)
  reached `FLATPAK VERIFIED` in the user installation (installed identity,
  sandbox, keyring round trip, PTY, controller fixtures, silent default-output
  audio). Bundle SHA-256:
  `a71cf0e088a9e3409f61244b0da34f7a61d4e046b30b7c53c5a25c30149d83ad`.
- After publication all six hosted assets were downloaded: every `SHA256SUMS`
  entry passed, the native and Arch executables matched the CI hash, the source
  archive's `Cargo.lock` matched with no `.git` or `.tools` entries, and the
  downloaded executable reported `ma-tui 3.0.0` and rendered its demo.
- Omapak: skipped pending explicit maintainer request.
- Limits as in the release notes: audio verification used silent default-output
  checks; audible physical playback, latency, and multi-room synchronization were
  not separately verified for this release; packages are unsigned and
  `BUILDINFO.json` is not a reproducible-build attestation.

## 3.0.0 preparation (2026-12-31)

3.0.0 brings back major quality-of-life improvements and fixes from
`@RomRider`'s fork (`RomRider/ma-tui`, Jérôme Wiedemann) alongside layout parity
and notification artwork: the rebuilt two-panel F2 settings screen (all options,
`Tab`/`Shift-Tab` panel navigation, mouse support, preserved saved credentials
for offline editing), live display updates without interrupting playback,
`track_action`, `spectrum = "off"`, `stream_format`, `remember_volume`,
`confirm_quit`, `audio_details` (default `true`), `braille_seek_bar`,
`player_buttons`, `library_hidden` entry visibility, custom `colors.toml`
palettes with transparent backgrounds and an F2 color editor, `F5` instant local
filtering in both `classic` and `panes`, queue item menu (`P`/right-click) with
Go to album/artist, `b`/`F3` home reset in `classic`, `Tab` access to the
library sidebar in `panes`, audio quality and DSP path display in both layouts,
remaining time and 1-row spectrum–seek gap, `panes` mouse controls and queue
toggle, streamlined 2-row `classic` bottom hints sharing row 1 with clickable
`/ Search · ? Help · F2 Settings` reminders (routine `Local audio` removed,
trouble states on the divider), album art in desktop track notifications
(`image-data`), 2s post-seek position guard, near-start track-transition hold
across progress bar and MPRIS, brief queue/playbar hold when switching
speakers, consistent speaker sorting, clearer offline state, expiring routine
notices, and quieter visible commands (`#135`–`#152`). No dependencies changed
since `2.0.0`.

### Candidate evidence

- Built on Arch Linux with `rustc 1.99.1 (58cf8f9c3 2026-10-13)`. `cargo check
  --offline` updated only `ma-tui`'s own version in `Cargo.lock` (`2.0.0` →
  `3.0.0`). `cargo fmt --check` and strict Clippy passed, `463` tests passed
  across `40` binaries with `14` ignored hardware/keyring/preview tests, and
  `tests/packaging_build_input.py` passed (`13` tests).
- The optimized `ma-tui 3.0.0` binary passed all six native PTY fixtures
  (`terminal_smoke.py`, `terminal_smoke.py sigterm`, `terminal_smoke.py hangup`,
  `connected_smoke.py`, `settings_smoke.py`, and `settings_smoke.py token`)
  detached from the parent controlling tty (`setsid -w`).
- `cargo audit` and final release artifact packaging (`MA_TUI_CI_BUILD`, Arch
  container verification, Flatpak verification, and `packaging/release.py`) wait
  on the main-branch CI run after merging.

## 2.0.0 publication (2026-12-31)

- Published [v2.0.0](https://github.com/brdweb/ma-tui/releases/tag/v2.0.0)
  as stable/latest at `2026-12-31T05:00:58Z`, with six assets: native archive,
  source archive, Arch package, Flatpak bundle, `BUILDINFO.json` and
  `SHA256SUMS`. The maintainer authorized GitHub release publication (skipping
  the Omapak catalog PR for now).
- The annotated tag resolves to `e765bd4b2619782eb6e56a340b56427805852193`,
  source tree `d3898b989dc8e8f8e424ef9f5205ef89c348d29c`, `Cargo.lock` SHA-256
  `20113c04283101a7d53ce37c1fe8c7ca70f63e5c8756b06b9d28cc537b30736b`.
  [Main CI run 52904783192](https://github.com/brdweb/ma-tui/actions/runs/52904783192)
  passed `Rust quality gates` and `RustSec advisory audit` and built the
  release artifact (`rustc 1.101.0 (4fe83d837 2026-12-22)`). Every package used
  that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA-256:
  `238c8f811b0a06d15473835569765bbeedcbeeb5497f7c05cb3d0cf044b0d5cd`; minimum
  glibc `2.39`. It passed the password and token settings PTY fixtures on the
  host.
- The disposable `archlinux:base` container passed install, integrity, startup,
  PTY, HTTP fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package
  SHA-256 is `714fcc0db26743b2051e098593f7096611fd7075645f4975675b556fdf5541d1`.
- The Flatpak (`packaging/flatpak/build.py` + `setsid -w python3
  packaging/flatpak/verify.py`, runtime `org.freedesktop.Platform/x86_64/26.08`)
  reached `FLATPAK VERIFIED` in the user installation (installed identity,
  sandbox, keyring round trip, PTY, controller fixtures, silent default-output
  audio). Bundle SHA-256:
  `9fe792e6407c08c096e924a1b6a87ecf8e932a8a297286b44d51b1e4d1b123c2`.
- After publication all six hosted assets were downloaded: every `SHA256SUMS`
  entry passed, the native and Arch executables matched the CI hash, the source
  archive's `Cargo.lock` matched with no `.git` or `.tools` entries, and the
  downloaded executable reported `ma-tui 2.0.0` and rendered its demo.
- Omapak: skipped per maintainer instruction for this release.
- Limits as in the release notes: audio verification used silent default-output
  checks; audible physical playback, latency, and multi-room synchronization were
  not separately verified for this release; packages are unsigned and
  `BUILDINFO.json` is not a reproducible-build attestation.

## 2.0.0 preparation (2026-12-30)

2.0.0 adds the optional bordered `panes` layout (`layout = "panes"`, keeping
`classic` as the default), optional mouse support (`mouse = true`, off by
default, both exposed in F2 settings), **Appears on** artist albums on Music
Assistant 2.11+, online provider fallback for library track lyrics (with a 90s
timeout), persistent search text with `Ctrl-U` clear, returning to search
results on `Esc`/`Backspace`, clearing stale queue errors, server-measured
playback position with HTTP `Date` skew adjustment and MPRIS snapshot advance,
Sendspin 1.0 message-name translation for Music Assistant 2.11+, `client/goodbye`
on quit/SIGTERM/SIGHUP with closed-PTY handling, single-speaker locking with
MPRIS handoff across running copies, direct `rustix` (`event`), and locked
dependency updates (`tokio` 1.55.0, `zbus` 6.10.0, `uuid` 1.30.0, `zune-jpeg`
0.5.19).

### Candidate evidence

- Built on Arch Linux with `rustc 1.99.1 (58cf8f9c3 2026-10-13)`. `cargo fmt
  --check` and strict Clippy passed, `402` tests passed with `14` ignored
  hardware/keyring/preview tests, and `tests/packaging_build_input.py` passed
  (`13` tests).
- The optimized `ma-tui 2.0.0` binary passed all six native PTY fixtures
  (`terminal_smoke.py`, `terminal_smoke.py sigterm`, `terminal_smoke.py hangup`,
  `connected_smoke.py`, `settings_smoke.py`, and `settings_smoke.py token`)
  detached from the parent controlling tty (`setsid -w`).
- `cargo audit` and final release artifact packaging (`MA_TUI_CI_BUILD`, Arch
  container verification, Flatpak verification, and `packaging/release.py`) wait
  on the main-branch CI run after merging.

## 1.4.0 publication (2026-12-25)

- Published [v1.4.0](https://github.com/brdweb/ma-tui/releases/tag/v1.4.0)
  as stable/latest at `2026-12-25T17:15:29Z`, with six assets: native archive,
  source archive, Arch package, Flatpak bundle, `BUILDINFO.json` and
  `SHA256SUMS`. The maintainer authorized publication and the Omapak update.
- The annotated tag resolves to `0f98bf7464afbf9e0ec213b6a81213067ca780ca`,
  source tree `1bc8916da89469a5e6f3a65552d1fa5bf6cb3174`, `Cargo.lock` SHA-256
  `009a6ec0174e04291f05e288144438b874450f23b47ae2f194eedd61a7f193f0`.
  [Main CI run 51818154007](https://github.com/brdweb/ma-tui/actions/runs/51818154007)
  passed `Rust quality gates` and `RustSec advisory audit` and built the
  release artifact (`rustc 1.101.0 (4fe83d837 2026-12-22)`). Every package used
  that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA-256:
  `79a51282bcf4a46c3c6575ee22896d568d4d5d3182e93b47774c62973f95c2dd`; minimum
  glibc `2.39`. It passed the password and token settings PTY fixtures on the
  host.
- The disposable `archlinux:base` container passed install, integrity, startup,
  PTY, HTTP fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package
  SHA-256 is `949d9ab1d6a294837afa97d55d9f2e0d7e4b72e76bd7e57bdaac5f1e2fbe4fea`.
- The Flatpak (`packaging/flatpak/build.py` + `setsid -w python3
  packaging/flatpak/verify.py`, runtime `org.freedesktop.Platform/x86_64/26.08`)
  reached `FLATPAK VERIFIED` in the user installation (installed identity,
  sandbox, keyring round trip, PTY, controller fixtures, silent default-output
  audio). Bundle SHA-256:
  `b75d0e88ba26d4477c05637f7509b622e4039769c371bea4052e21230803381e`.
- After publication all six hosted assets were downloaded: every `SHA256SUMS`
  entry passed, the native and Arch executables matched the CI hash, the source
  archive's `Cargo.lock` matched with no `.git` or `.tools` entries, and the
  downloaded executable reported `ma-tui 1.4.0` and rendered its demo.
- Omapak: [outcrop-labs/omapak#320](https://github.com/outcrop-labs/omapak/pull/320)
  pins `v1.4.0` and that commit, with `cargo-sources.json` regenerated from the
  tag's lockfile (390 external crates.io packages). It replaces the unmerged
  1.3.0 update (#319 there), which was closed. A fresh offline build from only
  those vendored sources (`rustc 1.99.1`, isolated `CARGO_HOME`) succeeded and
  ran its demo. An Omapak maintainer still has to merge the PR, so the catalog
  update is not yet published; see the PR for its `static-build` and
  `judge-report` results.
- Limits as in the release notes: Kitty graphics were checked by eye in kitty
  0.51.1 during PR review and verified by unit tests, not separately checked in
  Ghostty, WezTerm, or foot; audio verification used silent default-output
  checks; packages are unsigned and `BUILDINFO.json` is not a
  reproducible-build attestation.

## 1.4.0 preparation (2026-12-25)

1.4.0 adds Kitty graphics protocol support for album art (`album_art = "kitty"`
and automatic Kitty → Sixel → half-block probing), fetches 512-pixel covers for
Kitty and Sixel, sizes pixel covers using reported cell dimensions, adds a
`key_hints = false` compact one-line status bar setting (also exposed on the F2
settings screen), and includes the locked dependency updates (`zbus` 6.7.0,
`tokio` 1.54.2, and `zune-jpeg` 0.5.17).

### Candidate evidence

- Built on Arch Linux with `rustc 1.99.1 (58cf8f9c3 2026-10-13)`. `cargo fmt
  --check` and strict Clippy passed, `365` tests passed with `14` ignored
  hardware/keyring/preview tests, and `tests/packaging_build_input.py` passed
  (`13` tests).
- The optimized `ma-tui 1.4.0` binary passed all five native PTY fixtures
  (`terminal_smoke.py`, `terminal_smoke.py sigterm`, `connected_smoke.py`,
  `settings_smoke.py`, and `settings_smoke.py token`) detached from the parent
  controlling tty (`setsid -w`).
- `cargo audit` and final release artifact packaging (`MA_TUI_CI_BUILD`, Arch
  container verification, Flatpak verification, and `packaging/release.py`) wait
  on the main-branch CI run after merging.

## 1.3.0 publication (2026-12-22)

- Published [v1.3.0](https://github.com/brdweb/ma-tui/releases/tag/v1.3.0)
  as stable/latest at `2026-12-22T20:41:41Z`, with six assets: native archive,
  source archive, Arch package, Flatpak bundle, `BUILDINFO.json` and
  `SHA256SUMS`. The maintainer authorized publication and the Omapak update.
- The annotated tag resolves to `9c43f6170df70193544cdc5b3842bc45ebe9094e`,
  source tree `53273e34c54bb835ae8ab0cf332580abbfc77ea8`, `Cargo.lock` SHA-256
  `f97ab587b72de972a3d54b485106ba1c09af75ed7611ba80c2745a97705e04b4`.
  [Main CI run 51163093754](https://github.com/brdweb/ma-tui/actions/runs/51163093754)
  passed `Rust quality gates` and `RustSec advisory audit` and built the
  release artifact (`rustc 1.100.1 (20ddd0171 2026-11-25)`). Every package used
  that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA-256:
  `161154867a609ca842dd5f62f942a1d0594b6247e3dcca866ededb205f2e540f`; minimum
  glibc `2.39`. It passed the password and token settings PTY fixtures on the
  host.
- The disposable `archlinux:base` container passed install, integrity, startup,
  PTY, HTTP fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package
  SHA-256 is `e3da5add4bfef8b85243d1f59a79cb2386ae13403867c8a1e7743728ffc33a1e`.
- The Flatpak was built and verified in the disposable Ubuntu 24.04 container
  (`FLATPAK CONTAINER VERIFIED`) on the first attempt. Bundle SHA-256:
  `51e7dab5b01b7a330ea25657edd477e2460aabef1168a1040207aa251aacb0de`.
- After publication all six hosted assets were downloaded: every `SHA256SUMS`
  entry passed, the native and Arch executables matched the CI hash, the source
  archive's `Cargo.lock` matched, and the downloaded executable reported
  `ma-tui 1.3.0` and rendered its demo.
- Omapak: [outcrop-labs/omapak#319](https://github.com/outcrop-labs/omapak/pull/319)
  pins `v1.3.0` and that commit, with `cargo-sources.json` regenerated from the
  tag's lockfile (389 external crates.io packages). It replaces the unmerged
  1.2.1 update (#317 there), which was closed. A fresh offline build from only
  those vendored sources (`rustc 1.99.1`, isolated `CARGO_HOME`) succeeded and
  ran its demo. An Omapak maintainer still has to merge the PR, so the catalog
  update is not yet published; see the PR for its build and judge results.
- Limits as in the release notes: real sound was tried on one PipeWire laptop
  with the build before the version change, not with these final packages.
  Packages are unsigned and `BUILDINFO.json` is not a reproducible-build
  attestation.

## 1.3.0 preparation (2026-12-22)

1.3.0 adds playing from a chosen track, lyrics, bookmarks, a visible sleep timer
that can stop at the end of an item or chapter, and playlist editing. It
recognises the local speaker on Music Assistant 2.11, moves Sendspin to 0.4.0
and targets stable Music Assistant 2.11.1.

### Candidate evidence

- Built on a NixOS host through nix-shell. `cargo fmt --check` and strict Clippy
  passed, `355` tests passed with `14` ignored hardware/keyring/preview tests,
  and `tests/packaging_build_input.py` passed (`13` tests). `cargo audit` found
  only the existing allowed `rustix` warning.
- The optimized `ma-tui 1.3.0` binary passed all five PTY fixtures
  (`terminal_smoke.py`, `terminal_smoke.py sigterm`, `connected_smoke.py`,
  `settings_smoke.py` and `settings_smoke.py token`). On NixOS the settings
  fixture ran from a scratch copy with only its interpreter line changed; its
  background `/ws` assertions appear as before.
- Before the version change, the maintainer installed a Flatpak of `bb12df9`
  (the CI executable of run 51152150554) on a PipeWire laptop, used it with real
  sound, and reported that everything works. That is one machine and no
  measurement of latency or multi-room sync.
- The Flatpak verifier's silent default-output check is intermittent against
  PulseAudio's `module-null-sink`: it reports "Audio output callbacks stalled"
  when that sink pauses for about a second. In the same container 1.2.1 failed 10 of
  75 runs and this code 9 of 75; with PipeWire's PulseAudio server both passed
  40 of 40. A single failure with that message is not evidence of a
  regression. Repeat it against PipeWire before drawing a conclusion.

## 1.2.1 publication (2026-12-09)

- Published [v1.2.1](https://github.com/brdweb/ma-tui/releases/tag/v1.2.1)
  as stable/latest at `2026-12-09T16:17:09Z`, with six assets: native
  archive, source archive, Arch package, Flatpak bundle, `BUILDINFO.json` and
  `SHA256SUMS`. The maintainer authorized publication and the Omapak update.
- The annotated tag resolves to `eccd5263b13e896e24ab012d1fc73f2b2c9f0af8`,
  source tree `ae5b08920de8d62271f361bc7f16ef62394d3ed9`, `Cargo.lock` SHA-256
  `01c99172e2360757afee5333bd6991dbb030258eb6c2224862adc8f0d0a4a50f`.
  [Main CI run 48329923646](https://github.com/brdweb/ma-tui/actions/runs/48329923646)
  passed `Rust quality gates` and `RustSec advisory audit` and built the
  release artifact (`rustc 1.100.1 (20ddd0171 2026-11-25)`). Every final package
  used that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA-256:
  `6042a5074b94abb880f3155aec4ae76cde12dee6b4af4837f39837c6d843848b`; minimum
  glibc `2.39`.
- Arch staging ran on the host with the CI artifact. The disposable
  `archlinux:base` container passed install, integrity, startup, PTY, HTTP
  fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package SHA-256 is
  `0f9f9f6be5f3ab6c1e346f7ff474f7288f7e705153cdcc2244228a610484ac50`.
- The Flatpak (`packaging/flatpak/build.py` + `setsid -w python3
  packaging/flatpak/verify.py`, runtime `org.freedesktop.Platform/x86_64/26.08`)
  reached `FLATPAK VERIFIED` in the user installation (installed identity,
  sandbox, keyring round trip, PTY, controller fixtures, silent default-output
  audio). Bundle SHA-256:
  `6468621292c6e2be13f05770e0dd236a4abb0a1f5b940defdbaaa14faeaa9daf`.
- Hosted-asset verification downloaded all six assets from GitHub: every
  `SHA256SUMS` entry passed, extracted native and Arch executables matched
  `binary_sha256` and reported `ma-tui 1.2.1`, and `ma-tui-v1.2.1-source.tar.gz`
  matched `Cargo.lock` with no `.git` or `.tools` entries.
- Omapak: [outcrop-labs/omapak#317](https://github.com/outcrop-labs/omapak/pull/317)
  pins `v1.2.1` and `eccd5263b13e896e24ab012d1fc73f2b2c9f0af8`, with
  `cargo-sources.json` regenerated from the tag's lockfile (389 external
  crates.io packages). A fresh offline build from only those vendored sources
  (`rustc 1.99.1`, isolated `CARGO_HOME`) passed `cargo --offline fetch --locked`,
  `cargo --offline build --release --locked`, `--version`, and
  `--demo --snapshot`. Omapak's real Flatpak `static-build`
  ([run 48350733460](https://github.com/outcrop-labs/omapak/actions/runs/48350733460))
  passed, and `judge-report` recommended `accept`. The PR still awaits
  Omapak maintainer merge, so the catalog update is not yet published.
- Limits as in the release notes: silent default-output audio only; physical
  audible desktop playback and hardware media keys were not separately
  exercised; packages are unsigned and `BUILDINFO.json` is not a
  reproducible-build attestation.

## 1.2.1 preparation (2026-12-09)

1.2.1 stops `media_item_played` mid-playback scrobbler heartbeats
(`is_playing: true`, `fully_played: false`) from triggering `Event::Playlog`
reloads during active playback, and includes the locked dependency updates
merged after 1.2.0 (`url` for RUSTSEC-2026-0592, `serde_json` 1.0.157 for
RUSTSEC-2026-0649/0650/0659, `zbus` 6.5.0, `clap` 4.6.10, `anyhow` 1.0.105,
`uuid` 1.29.3, `serde` 1.0.230 and `pin-project-lite` 0.2.19).

### Candidate evidence

- Built on Arch Linux with system Rust (`cargo fmt --check` and strict Clippy
  passed). All ordinary Rust test targets passed (`312` passed, `14` ignored
  hardware/keyring/preview tests), and `tests/packaging_build_input.py` passed
  (`13` tests).
- The optimized `ma-tui 1.2.1` binary passed all five native PTY fixtures
  (`terminal_smoke.py`, `terminal_smoke.py sigterm`, `connected_smoke.py`,
  `settings_smoke.py`, and `settings_smoke.py token`) detached from the
  parent controlling tty (`setsid -w`).
- Pre-release Flatpak testing of the event fix against the user's Music
  Assistant 2.10.15 + PinePods stack confirmed improved responsiveness while
  browsing **Unplayed podcasts** during playback.
- RustSec `cargo audit` and final release artifact packaging (`stage.py`,
  disposable Arch container, Flatpak verifier, and `release.py`) wait on the
  main-branch CI run (`MA_TUI_CI_BUILD`) after merging.

## 1.2.0 publication (2026-11-13)

- Published [v1.2.0](https://github.com/brdweb/ma-tui/releases/tag/v1.2.0)
  as stable/latest at 13:25:46 UTC, with six assets: native archive, source
  archive, Arch package, Flatpak bundle, `BUILDINFO.json` and `SHA256SUMS`.
  The maintainer authorized publication, the Flatpak verifier and the Omapak
  update.
- The annotated tag resolves to `e16911415f4012e012bc0544104228f29979b99f`,
  source tree `91698b6c94e9b6c4f1d9aae020440d7b4ce636d2`.
  [Main CI run 43432141060](https://github.com/brdweb/ma-tui/actions/runs/43432141060)
  passed the quality gates and RustSec audit and built the release artifact
  (rustc 1.100.0). Every package used that artifact through `MA_TUI_CI_BUILD`.
- Final native executable SHA256:
  `e4b375362b890b08585828c4e5ece710125f1fb3956c10cf23e03bfb61950b92`;
  minimum glibc 2.39. In Ubuntu 24.04 it passed the terminal (quit and
  SIGTERM), connected-controller, password-settings and token-settings PTY
  fixtures.
- Arch staging ran on the host with the CI artifact. The disposable
  `archlinux:base` container passed install, integrity, startup, PTY, HTTP
  fixtures and uninstall (`ARCH PACKAGE VERIFIED`). The package SHA256 is
  `a7ac30b4ca7efcfb5f7b28862db6885954ec0a998fe0d442780b36bf09c31b56`.
- The Flatpak was built and verified in the disposable Ubuntu 24.04 container
  described in `packaging/flatpak/README.md`, with private buses, a throwaway
  keyring and a null sink. It reached `FLATPAK VERIFIED` (installed identity,
  sandbox, keyring, PTY, controller, silent audio). Bundle SHA256:
  `3edfa593b31c447c34e054b85eec7ae5902a0bda6219e4d0b029ff03241fe95d`.
- `packaging/release.py` bundled the assets in Ubuntu 24.04 from the clean
  release commit. After publication all six hosted assets were downloaded:
  every `SHA256SUMS` entry passed, the native and Arch executables matched the
  CI hash, the source archive's `Cargo.lock` matched and it holds no `.git`
  or `.tools`, and the downloaded executable reported `ma-tui 1.2.0` and
  rendered its demo in Ubuntu 24.04.
- Omapak: [outcrop-labs/omapak#312](https://github.com/outcrop-labs/omapak/pull/312)
  pins `v1.2.0` and that commit, with `cargo-sources.json` regenerated from
  the tag's lockfile (391 registry crates). A fresh offline build from only
  those vendored sources succeeded and ran its demo. Omapak's real Flatpak
  `static-build` compiled `ma-tui v1.2.0` and passed, and its judge report
  recommended "accept". The PR still needs an Omapak maintainer's merge, so
  the catalog update is not yet published.
- Limits as in the release notes: null-sink audio only, 2.11 features checked
  against fixtures and a disposable 2.11.0b8 server, assets unsigned and not
  reproducible-build attestations.

## 1.2.0 preparation (2026-11-13)

1.2.0 adds chapters, the details pane, episode dates and numbers, paged
episode listings, the server-side unplayed filter, transcripts, the 2.11 sort
and favourites forms, and Sendspin 0.3.8. It retargets stable Music Assistant
2.10.9 (Issue #68). Publication, tagging and the Omapak update still need
the maintainer's explicit authorization.

### Candidate evidence

- Built on a NixOS host with Rust 1.95 through nix-shell. Formatting passed and
  311 tests passed. Strict Clippy reports only the two pre-existing
  `collapsible_match` hits in `src/audio.rs` from that clippy version; it passes
  with that lint allowed, and CI's pinned toolchain passes it. The optimized
  executable reports `ma-tui 1.2.0`. `cargo audit` with 1509 advisories found
  none beyond the existing allowed `rustix` warning.
- The release binary passed the terminal, connected-controller, password
  settings and token settings PTY fixtures. On NixOS the settings fixture's
  secret-tool double needs `#!/usr/bin/env python3`, and it was run from a
  scratch copy with only that line changed. Its background `/ws` assertions
  appear as before.
- Sendspin 0.3.8 live checks (null output, no audible playback) passed against
  disposable 2.10.9 and 2.11.0b8 servers and the maintainer's 2.10.4 server;
  see "Stable target review (2026-11-12)" in `docs/architecture.md`.
- The host binary links the Nix store, so it cannot be packaged for Arch or
  Flatpak. Arch staging and container verification, and the Flatpak build and
  verifier, run after merge with the CI `ma-tui-release-build` artifact of the
  merged main commit (step 4). The Flatpak verifier's disposable keyring item
  and silent output stream need the maintainer's authorization.

## 1.1.1 publication (2026-10-09)

- Published [v1.1.1](https://github.com/brdweb/ma-tui/releases/tag/v1.1.1)
  as stable/latest at 14:51:13 UTC, with six assets: native archive, source
  archive, Arch package, Flatpak bundle, `BUILDINFO.json` and `SHA256SUMS`.
- The annotated tag resolves to `ef4c9237fa056603c1f8e796e60ba36a07230f2f`,
  source tree `ecca5c35a574aa8cc1e080108c5589f62bf0a24b`.
  [Main CI run 37945356369](https://github.com/brdweb/ma-tui/actions/runs/37945356369)
  passed quality checks, packaging tests, optimized build and RustSec audit.
  Every final wrapper used that run's release-build artifact through
  `MA_TUI_CI_BUILD`, not the earlier dirty candidate.
- Final native executable SHA256:
  `e2aa6932fea5b4577e4446907a646920be699f5b7267df106b5833a20c38fb0c`.
  Native PTY/settings/controller fixtures and Arch install, integrity,
  startup, PTY/controller and uninstall checks passed.
- Final Flatpak bundle SHA256:
  `2895de42a66feb8feec42928a46bc2882910f8ffdc6c790a5e0d220305cf6fda`.
  The corrected disposable-container workflow again reached `FLATPAK VERIFIED`.
  Final `BUILDINFO.json` and `VERIFIED.json` are retained in
  `.tools/flatpak-package/`; the full output is
  `.tools/release-1.1.1/final-flatpak-verification.log`.
- Downloaded all hosted assets after publication. Every checksum passed;
  native/Arch executable, source lockfile and Flatpak identities matched the
  final CI provenance. The downloaded native executable passed version and
  demo-snapshot checks inside Ubuntu 24.04. Remote tag, stable/latest flags
  and the six hosted asset names were verified.
- Audio verification used a disposable null sink. Audible desktop playback,
  media keys, notifications and real desktop integration remain unqualified.
  The published assets are unsigned and are not reproducible-build attestations.

## 1.1.1 preparation (2026-10-09)

Music Assistant [2.10.5](https://github.com/music-assistant/server/releases/tag/2.10.5)
is already stable (published 2026-10-02); this release is not waiting for an
upstream stable promotion. The candidate retains Sendspin 0.3.7 and excludes
2.11-only features. Candidate qualification did not publish, tag or install
on the host. Final GitHub publication and Omapak submission were subsequently
authorized on 2026-10-09, with the desktop coverage limits below retained.

### Candidate evidence

- Built with the repository-local Rust 1.98.1 toolchain in a disposable Ubuntu
  24.04 container. Formatting and strict Clippy passed; ordinary Rust targets
  passed with 224 tests and 14 ignored. The locked optimized executable reports
  `ma-tui 1.1.1`; its native glibc requirement is 2.39.
- All five native PTY fixtures passed: demo quit, demo SIGTERM, connected
  controller, password settings and token settings. The settings fixture still
  emits its previously documented background assertions for unsupported `/ws`
  requests; these passes do not qualify its event path.
- The real CPAL null-output integration and three opt-in device-output tests
  passed: callback progress/buffer size, the full advertised PCM buffer, and
  delay resets before audio/after clock reset.
- All 13 packaging build-input tests passed. The staged candidate Arch package
  passed install, integrity, version, desktop/icon/license checks, demo,
  device enumeration, terminal/controller fixtures and removal in a disposable
  Arch container. This was a dirty precommit candidate, not final-source
  provenance or verification of a GitHub CI artifact.
- RustSec audit scanned 403 locked dependencies with the fetched advisory
  database and reported no vulnerabilities. Its crates.io index refresh emitted
  a registry-path warning; this is not evidence of registry freshness.
- The earlier disposable-container attempt installed Platform 26.08, but
  failed before package construction with Bubblewrap's
  `Creating new namespace failed: Operation not permitted`, even with private
  system and session buses. No artifact was qualified by that attempt.
  The cause was the rootless Docker container defaults, not the VM: seccomp
  blocked `unshare(CLONE_NEWUSER)` and masked `/proc` prevented mounting proc.
  Both per-container options, `--security-opt seccomp=unconfined` and
  `--security-opt systempaths=unconfined`, are required. Never apply them
  daemon-wide or to other containers; `--cap-add SYS_ADMIN` is not a substitute.
- The corrected Ubuntu 24.04 container run used both options only on that
  disposable container. A non-root builder (UID 1001) reused the qualified
  native executable; its SHA256 remained
  `42fc9d593de0638c58ef8ef09d9625b0d94fc65e06b85a853992ffd97fed3b72`.
  `python3 packaging/flatpak/build.py` built the helper with Ubuntu GCC 13.3,
  installed the bundle with `flatpak install --user --noninteractive`, and
  passed `flatpak run io.github.brdweb.MaTui` with `--version`,
  `--demo --snapshot` and `--list-devices`.
- `python3 packaging/flatpak/verify.py` reached `FLATPAK VERIFIED`: installed
  binary/helper and documentation identities, native-config isolation,
  synthetic GNOME keyring store/lookup/clear, PTY quit and SIGTERM, local
  controller fixtures and the silent default-output test all passed. The
  private session used `dbus-run-session` and PulseAudio's `ma_tui_fixture`
  null sink. No Omarchy theme was present, so its conditional identity check
  did not run. Audible playback, media keys, notifications and real desktop
  integration were not qualified.
- The initial candidate bundle was
  `.tools/flatpak-package/ma-tui-v1.1.1-linux-x86_64.flatpak`, SHA256
  `3b602b408d2017b0cf9c2f2a75f7598ef1821157448a3afe52794f634d35bde0`.
  Its local staging records have since been replaced by the final CI-derived
  bundle and matching records described above. The original successful
  candidate-container output remains at
  `.tools/release-1.1.1/flatpak-container-verification.log`. The disposable
  container was removed; its homes, buses, keyring and audio service were
  never mounted from the host. The upstream helper emitted an unused-result
  compiler warning, and ALSA device enumeration warned about absent physical
  cards/OSS; neither prevented the verified PulseAudio default-output test.
- A disposable official Music Assistant 2.10.5 container, API schema 65,
  passed real-TUI authentication, Sendspin registration, synthetic WAV playback
  accepted by ALSA null, advancing queue position, an external volume update
  reaching the TUI, queue clear via F4/c, and terminal restoration. The image
  digest was `sha256:28023f8c0d96ca2496391f3218a6d70d7ef3ba84db846b3a3f3cd9ce7ef8aedc`.
  Only a synthetic account/media and private temporary server data were used;
  no existing Music Assistant server or physical speaker was accessed.

Native, Arch and target-server logs are retained under
`.tools/release-1.1.1/`. The disposable server was stopped and removed. The
synthetic HTTP audio server logged a connection reset during stream shutdown;
all target-server assertions passed. Null output is not audible-playback proof.

### Publication gates

1. Desktop/provider qualification remains incomplete: audible local output,
   the intended remote speaker, media keys, notifications, codecs, restart
   and multi-room coverage must not be claimed from container/null output.
   Publication was authorized with these limitations explicitly documented.
2. Build and verify the Flatpak against Platform 26.08. This gate can be met
   in a disposable container using both sandbox options above, a private
   session bus, unlocked Secret Service and PulseAudio-compatible null output;
   see `packaging/flatpak/README.md`. Container null output does not qualify
   audible desktop playback, media keys, notifications or desktop integration.
   Native and Arch verification do not satisfy the Flatpak gate.
3. With authorization, commit/merge the preparation, obtain a passing CI/audit
   run for that exact main commit, and use its release-build artifact. Restage
   and reverify packages against that clean committed source, including the
   final documentation. Candidate packages do not establish final provenance.
4. Run the existing release bundler only after both package gates pass. It
   requires clean source and matching package identities/Flatpak verification.
   Tagging, upload, publication and hosted-asset checks follow the authorized
   procedure above. Omapak builds independently from the tag through its
   catalog recipe; submission does not establish publication until its human
   maintainer merges and the repository build/deployment succeeds.

## 1.0.0 validation (2026-09-23)

The release was prepared and tested locally, on a precommit candidate, before
the release commit. GitHub publication uses the optimized executable built by
the main-branch CI run, followed by package verification of that exact
artifact, as for 0.9.3.

- Formatting and strict Clippy passed; all ordinary Rust targets passed with
  187 tests and 14 ignored. The optimized binary reports `ma-tui 1.0.0` and shows
  `MA-TUI v1.0.0` in the header.
- All five native terminal fixtures passed: quit, SIGTERM, connected controller
  (now also favourite, sort, start radio, add to playlist and save queue), password
  settings and token settings.
- A throwaway session-bus fixture drove the native binary and the installed
  Flatpak over MPRIS: identity, status, title/artists/album metadata and volume
  read correctly; PlayPause, Next, Pause and Volume reached the fixture server;
  the bus name was released on quit. The Flatpak's session-bus policy is limited
  to owning `org.mpris.MediaPlayer2.ma_tui` and talking to
  `org.freedesktop.Notifications` and `org.freedesktop.secrets`.
- The staged build passed the disposable Arch container verification:
  install, integrity, startup, PTY, HTTP fixtures and removal.
- The Flatpak built by `packaging/flatpak/build.py` passed
  `packaging/flatpak/verify.py` in the user installation: binary/helper
  identity, version/demo/devices, native-config isolation, Omarchy theme
  identity, a disposable real keyring round trip, quit/SIGTERM, the connected
  controller fixture and the silent real default-output test.
- RustSec `cargo audit` of the locked graph (403 crates, including the new zbus
  dependencies) reported no advisories.
- The user ran the Flatpak candidate against their Music Assistant server and
  confirmed the new browsing, favourites, radio and playlist features. Media
  keys were not exercised by hand (no media keys on the test keyboard); MPRIS
  was verified over the session bus as above.

Omapak builds its own Flatpak from the tagged source through its catalog
recipe (`apps/io.github.brdweb.MaTui/` in outcrop-labs/omapak); the GitHub
release bundle is not that build.

## 0.9.3 validation (2026-09-17)

The release was prepared and tested locally before GitHub publication was
authorized. The audio changes keep isolated
ALSA underruns and the exact transient `snd_pcm_avail_delay` I/O error connected
when new callbacks prove recovery. Persistent errors, repeated recovery
episodes, and stalled callbacks still trigger bounded rebuilding. Diagnostics
show the backend, format, callback sizes/gaps and recovery counts; optional
`output_buffer_frames` preserves the backend default when omitted. RTKit is an
optional Arch host dependency, with guidance shipped in every package.

Validation on the final source and rebuilt packages:

- Formatting and strict Clippy passed; all ordinary Rust targets passed with
  156 tests and 14 ignored. Seven opt-in native audio tests passed, covering
  ALSA null, actual default output and requested 1024/2048-frame buffers.
- Deterministic health tests cover isolated, repeated and persistent XRUN/EIO
  reports, exact error matching, callback startup/stalls, slow periods, mixed
  errors and deadlines that repeated reports cannot extend. Existing reconnect,
  missing-device, cancellation, configuration and gain-preservation tests pass.
- The optimized 0.9.3 binary passed all five native terminal fixtures: quit,
  SIGTERM, connected controller, password settings and token settings.
- The rebuilt Arch package passed installation, integrity, packaged-guide
  identity, startup, terminal/controller fixtures and removal in a container.
- The rebuilt Flatpak passed installed bundle/binary/helper/guide identity,
  configuration isolation, theme access, a disposable real keyring round trip,
  terminal/controller fixtures, callback monitoring on ALSA null, and all four
  null/default/1024/2048 endpoint fixtures in a separate installation.
- Three further silent runs on the physical default output passed. Two
  reproduced the original timing error and reported `timing 1/1 recovered`,
  with 512-frame callbacks continuing at about 11 ms maximum gap. An earlier
  retaining-stream probe independently measured recovery within 10–20 ms.
  These are silent runtime checks, not prolonged audible playback evidence.

The original installed app commit was preserved. Its earlier running instance
had already exited before the final checks; the pre-existing instance set was
unchanged by verification. Logs and package identities are in
`.tools/release-0.9.3-prep/` and
`.tools/flatpak-093-verify/ISOLATED-VERIFICATION.json`.
The standard Flatpak verifier also passed against that isolated installation;
`.tools/flatpak-package/VERIFIED.json` matches the final bundle and binary.

The settings fixtures pass but their HTTP-only test handlers emit background
assertion tracebacks for the event client's `/ws` requests. This is fixture
noise, not a clean validation of the WebSocket path; dedicated event/controller
fixtures cover stream behavior separately.

The precommit candidates established the runtime checks above. GitHub publication
uses the optimized executable built by the main-branch CI run, followed by
package verification of that exact artifact. Final bundling requires a clean
committed tree, records HEAD in BUILDINFO and archives that commit as the source
asset. Native/Arch/Flatpak packages share the verified executable; the Flatpak's
libsecret helper and the packaging wrappers are built locally. No signing or
reproducible-build attestation is implied.

Prolonged audible playback and recovery after a physical-device failure remain
separate checks. Silent callback tests do not establish audible reliability,
acoustic latency or multi-room synchronization.

## 0.9.1 validation (2026-09-16)

A patch release for RUSTSEC-2026-0285 in rustls, which 0.9.0 shipped: the
advisory was published two days before that release and the audit caught it on
the release commit. Formatting, strict Clippy, all test targets, the five
terminal fixtures, the Arch package through install/verify/uninstall in a
disposable container, and the Flatpak through identity, sandbox, keyring, PTY,
controller and silent-audio verification were re-run on a clean checkout of the
release commit. No live server test was repeated for this release; nothing in it
changes how the server is talked to beyond the TLS library.

## 0.9.0 validation (2026-09-16)

Rust formatting, strict Clippy and all ordinary test targets passed (108 tests).
All five native terminal fixture runs passed. The Arch package passed
installation, integrity, desktop and license validation, startup, device
enumeration, PTY/controller fixtures and removal in a disposable Arch container.
The installed Flatpak passed binary/helper identity, demo/device enumeration,
native-config isolation, host theme identity, a real Secret Service round trip,
quit/SIGTERM terminal restoration, the connected controller fixture and the
silent real default-output test.

Three crates entered the graph with no license file of their own —
ratatui-termina, vtparse and wezterm-input-types, all MIT. Copies were taken
from each published crate's own recorded commit, read from its
`.cargo_vcs_info.json`, and their provenance is listed in
`packaging/arch/README.md`. The staging script fails on a dependency with no
license files, which is how they were found.

Live verification during development covered the event stream, podcast browsing
and progress, album art as sixel in foot, and local playback against Music
Assistant 2.10.2 on the development laptop. Acoustic latency, multi-room
synchronization, prolonged playback, broader codec and hardware coverage and
live server-restart recovery were not tested for this release. The sixel encoder
was checked against the specification and by eye in foot, not against other
terminals claiming sixel support.

## First beta validation (2026-09-08)

Rust formatting, strict Clippy and all ordinary test targets passed. All five
native terminal fixture runs passed (quit, SIGTERM, connected music/controls,
password settings and token settings). The Arch package passed installation,
integrity, desktop validation, startup, PTY/controller fixtures and removal in a
disposable Arch container. The installed Flatpak passed binary/helper identity,
demo/device enumeration, native-config isolation, host theme identity, a real
Secret Service round trip, quit/SIGTERM terminal restoration, the connected
controller fixture and the silent real default-output test. Flatpak tests used
synthetic credentials and local servers; live acoustic playback was previously
confirmed in the native application. The audio enumeration emits warnings for
unavailable OSS/direct ALSA outputs; its PulseAudio default stream passed.

## Second beta validation (2026-09-08)

Rust formatting, strict Clippy and all ordinary test targets passed on the
renamed tree. All five native terminal fixture runs passed. The Arch package
passed installation, integrity, desktop and license validation, startup,
PTY/controller fixtures and removal in a disposable Arch container. The
installed Flatpak passed binary/helper identity, demo/device enumeration,
native-config isolation, host theme identity, a real Secret Service round trip,
quit/SIGTERM terminal restoration, the connected controller fixture and the
silent real default-output test.

Two packaging gates were repaired to reach this point, both broken before the
rename. `verify-container.sh` never copied the LICENSE that `PKGBUILD.in` began
listing as a source, so makepkg failed; the script now copies it and checks the
installed copy. The Flatpak targeted Freedesktop Platform 25.08 while this build
host had moved to glibc 2.44, which the runtime's glibc 2.42 cannot satisfy;
the build now targets 26.08 and compares the staged executable's glibc
requirement with the runtime before building.

Live audible playback was not re-tested for this release; the visualizer and
control changes were exercised through fixtures and the offline demo only.
