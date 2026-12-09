<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/banner-dark.svg">
    <img src="assets/brand/banner-light.svg" alt="sastrakit: the Rust library behind SASTRA student apps" width="100%">
  </picture>
</p>

<p align="center">
  <a href="https://github.com/Opennet-sastra/sastrakit/actions/workflows/ci.yml"><img src="https://github.com/Opennet-sastra/sastrakit/actions/workflows/ci.yml/badge.svg?branch=master" alt="CI"></a>
  <a href="#license"><img src="https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue" alt="License: MIT OR Apache-2.0"></a>
  <img src="https://img.shields.io/badge/rust-1.91%2B-orange?logo=rust" alt="Rust 1.91+">
  <a href="https://github.com/Opennet-sastra/sastrakit/releases/latest"><img src="https://img.shields.io/github/v/release/Opennet-sastra/sastrakit" alt="Latest release"></a>
</p>

**sastrakit** is an unofficial, open-source Rust library for building SASTRA
student apps. It logs into the student portal, solves the captcha on the
device, and scrapes attendance, marks, grades, courses and syllabus PDFs into a
local SQLite database. No servers: your app talks to SASTRA directly, and the
data never leaves the phone.

Bring your own UI. sastrakit handles the portal.

## Features

- **Portal login** for the student portal, with the parent portal (date-of-birth
  login) as an automatic fallback.
- **On-device captcha solving** with an embedded ONNX model running on
  [`tract`](https://github.com/sonos/tract). No OCR service, no network call.
- **30 portal pages parsed** into typed Rust structs: profile, courses,
  timetable, attendance (summary, hour-wise, monthly), internal marks, grades,
  CGPA, exams, hostel, fees and receipts, and more.
- **Syllabus PDFs** for every registered course, downloaded only when they
  change and stored in the database.
- **Offline-first SQLite storage.** Reads never touch the network, so cached
  data shows instantly and works offline.
- **Change events**: "new marks", "grade published", "fee due", so your app
  can notify the student.
- **Resilient sync**: resources fail independently, expired sessions are
  renewed silently, and layout changes are reported instead of returning
  empty lists.
- **Encrypted credentials** with an OS-backed vault: AES-256-GCM, with the key
  in the OS keyring or the Android Keystore.
- **Public website** scraper for `sastra.edu` news, calendar and curriculum.
- **Built for Android and desktop**: the vault supports the Android Keystore
  and the Linux, Windows and macOS keyrings.

## How it fits together

<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/brand/architecture-dark.svg">
    <img src="assets/brand/architecture-light.svg" alt="Your app calls sastrakit on the device; sastrakit talks to SASTRA's portals over HTTPS and stores everything in a local SQLite database" width="100%">
  </picture>
</p>

## Quick start

Add sastrakit from git. The captcha solver is a separate crate, so apps that
solve captchas another way don't pay for the model.

```toml
[dependencies]
sastrakit = { git = "https://github.com/Opennet-sastra/sastrakit", tag = "v1.0.0", features = ["os-vault"] }
captcha = { package = "sastrakit-captcha", git = "https://github.com/Opennet-sastra/sastrakit", tag = "v1.0.0" }
async-trait = "0.1"
tokio = { version = "1", features = ["rt-multi-thread", "macros"] }
```

On Linux, the `os-vault` feature needs the D-Bus headers (`libdbus-1-dev` on
Debian and Ubuntu).

```rust
use std::sync::Arc;

use async_trait::async_trait;
use sastrakit::{
    CaptchaImage, CaptchaSolver, KitConfig, OsVault, PortalError, Sastrakit, SyncOptions,
    VaultConfig,
};

/// Solves the portal captcha on the device with the bundled OCR model.
struct OnDeviceOcr;

#[async_trait]
impl CaptchaSolver for OnDeviceOcr {
    async fn solve(&self, image: &CaptchaImage, _attempt: u32) -> Result<String, PortalError> {
        captcha::solve_captcha_bytes(&image.bytes).map_err(PortalError::Configuration)
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    let data_dir = std::env::temp_dir().join("sastrakit-quickstart");

    // Credentials are sealed with AES-256-GCM; the key lives in the OS keyring / Android Keystore.
    let vault = OsVault::open(VaultConfig {
        service: "my-sastra-app".into(),
        account: "default".into(),
        data_dir: data_dir.clone(),
    })?;
    let kit = Sastrakit::open(
        KitConfig::new(&data_dir),
        Arc::new(vault),
        Arc::new(OnDeviceOcr),
    )?;

    if !kit.is_logged_in() {
        let reg_no = std::env::var("SWI_REG_NO")?;
        let password = std::env::var("SWI_PASSWORD")?;
        kit.login(&reg_no, &password).await?;
    }

    // Fetch everything from the portal into SQLite.
    let report = kit.sync(SyncOptions::default()).await?;
    println!("{} resources updated", report.updated.len());

    // Reads never touch the network: they work offline, straight from the database.
    for course in kit.attendance_summary()? {
        println!(
            "{:<12} {:>3}/{:<3} hours present",
            course.course_code, course.present_hours, course.total_hours
        );
    }

    // Download the syllabus PDF of every registered course (only new or changed files).
    kit.sync_syllabi(false).await?;
    for pdf in kit.syllabus_index()? {
        println!("{}: {} bytes", pdf.course_code, pdf.size);
    }
    Ok(())
}
```

This is [`crates/sastrakit/examples/quickstart.rs`](crates/sastrakit/examples/quickstart.rs),
compiled by CI. Run it with your own account:

```sh
SWI_REG_NO=... SWI_PASSWORD=... cargo run -p sastrakit --example quickstart --features os-vault
```

For live updates, `kit.subscribe()` returns a stream of events (resource
updated or failed, credentials invalid, online or offline, sync finished).

## Crates

Apps depend on `sastrakit` only. It re-exports everything an app needs.

| Crate | What it does |
|---|---|
| [`sastrakit`](crates/sastrakit) | The facade: login, prioritised sync, change events, offline reads, syllabi. |
| [`swi-portal`](crates/swi-portal) | Read-only client and page parsers for the student and parent portals. |
| [`swi-core`](crates/swi-core) | Shared portal types: errors, `FetchResult`, `Session`, `CaptchaSolver`. No I/O. |
| [`sastrakit-storage`](crates/storage) | SQLite schema, migrations, typed writes and reads, change sets. |
| [`sastrakit-vault`](crates/vault) | OS-backed credential vault (keyring, Android Keystore). Feature `os-vault`. |
| [`sastrakit-captcha`](crates/captcha) | On-device captcha OCR with an embedded ONNX model. |
| [`sastrakit-scraper`](crates/scraper) | Scraper for the public `sastra.edu` website. |
| [`sastrakit-domain`](crates/domain) | Data types for the public-site scraper. No I/O. |

See [docs/architecture.md](docs/architecture.md) for the data flow, the page
engine rules and the storage schema.

## Privacy

- Your register number and password are sent **only to SASTRA's own portal**,
  over HTTPS with certificate verification always on.
- Everything sastrakit fetches is stored **locally in SQLite** on your device.
  There is no sastrakit server, no analytics and no telemetry.
- Passwords and sessions are stored only as ciphertext, sealed with a key that
  stays in the OS keystore.
- The portal client is read-only: it never submits forms that change data.
- `logout()` wipes the local database.

## Used by

- [**opennet**](https://github.com/Opennet-sastra/opennet): an open-source
  SASTRA student app built with Dioxus.

Building something with sastrakit? Open a pull request to add it here.

## Contributing

Contributions are welcome, especially fixes for portal pages whose layout
changed. Read [CONTRIBUTING.md](CONTRIBUTING.md), then run the same gate as CI:

```sh
just check   # rustfmt, clippy -D warnings, tests
```

Never commit credentials, cookies or real student data. Fixtures must be
sanitized.

## Security

Please report vulnerabilities privately; see [SECURITY.md](SECURITY.md).

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE))
- MIT license ([LICENSE-MIT](LICENSE-MIT))

at your option. The captcha model is derived from
[ddddocr](https://github.com/sml2h3/ddddocr) (MIT); see [models/README.md](models/README.md).

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in sastrakit by you, as defined in the Apache-2.0 license, shall
be dual-licensed as above, without any additional terms or conditions.

## Contributors

sastrakit was built by:

| | Contributor | Work |
|---|---|---|
| <a href="https://github.com/megabyte44"><img src="https://github.com/megabyte44.png?size=80" width="48" alt="megabyte44"></a> | **[Punith](https://github.com/megabyte44)** | The `Sastrakit` API, portal page engine, SQLite storage and sync, credential vault, on-device captcha OCR |
| <a href="https://github.com/ShrikrishnaKumaran"><img src="https://github.com/ShrikrishnaKumaran.png?size=80" width="48" alt="ShrikrishnaKumaran"></a> | **[Shrikrishna](https://github.com/ShrikrishnaKumaran)** | Public website scrapers (`sastrakit-scraper`, `sastrakit-domain`), the first `swi-core` and `swi-portal` login / session / logout, and the syllabus PDF store |

The repository was published as a single `v1.0.0` commit, so GitHub's
contributor list shows only one author; this table records everyone's work
from the development history.

## Disclaimer

sastrakit is an independent, community project. It is **not affiliated with,
endorsed by or supported by SASTRA Deemed University**. "SASTRA" is used only
to describe what the library works with. Use it only with your own account and
in line with the university's rules. The portal can change at any time, and
parts of the library may stop working until they are updated.
