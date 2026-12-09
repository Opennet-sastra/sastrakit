# Contributing to sastrakit

Thanks for helping. Bug reports, parser fixes for pages that changed, and new
portal pages are all welcome.

## Workflow

1. Fork the repository and branch from `master`.
2. Keep each pull request to one change.
3. Run `just check` (rustfmt, clippy with warnings denied, tests). CI runs
   the same gate.
4. Pull requests are squash-merged into `master`.

Use [Conventional Commits](https://www.conventionalcommits.org/) for titles:
`feat: parse the hall ticket page`, `fix: handle an empty captcha response`.

## Layer rules

- Apps depend on the `sastrakit` crate only.
- `swi-core` and `sastrakit-domain` contain no I/O.
- `sastrakit-storage` knows nothing about HTTP; `swi-portal` and
  `sastrakit-scraper` never write to the database.
- The `sastrakit` crate is the only place that wires sources into storage.

See [docs/architecture.md](docs/architecture.md) for the full picture,
including the page-engine rules every portal page follows. To add a portal
page, implement `PortalResource` and register it in `Registry::builtin`
(`crates/sastrakit/src/registry.rs`).

## Scope

This repository is the library only. UI code, screens and app packaging belong
in an app repository, such as [opennet](https://github.com/Opennet-sastra/opennet).
If an app needs data the library doesn't offer, open an issue.

## Ground rules

- Everything runs on the device: no backend servers or third-party APIs.
- The portal client stays read-only. Never add requests that change data.
- Never disable TLS certificate verification.
- **Never commit credentials, session cookies or real student data.**
  Sanitize every HTML fixture: replace names, register numbers, dates of
  birth, phone numbers and emails with obvious placeholders.
- Library crates log through the `log` crate and never use `println!`.
