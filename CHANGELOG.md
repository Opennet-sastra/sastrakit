# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - 2026-12-15

### Added

- `Sastrakit::virtual_id_card()` and `PortalClient::download_virtual_id_card()`: the student's
  virtual ID card (`academy/report/PrintVirtualIDCard.jsp`) as a PDF. Not stored.

## [1.0.0] - 2026-12-09

First public release.

### Added

- `sastrakit` facade: `Sastrakit::open`, login and logout, prioritised
  `sync()` with change events, and offline-first typed reads.
- Student portal client (`swi-portal`) with parsers for profile, course
  registration and history, timetable, attendance (summary, hour-wise,
  monthly), internal marks, grades and semester results, exam schedules,
  hostel details, hostel and attendance logs, fees and receipts, and more.
- Parent portal (date-of-birth login) as an automatic fallback source.
- Syllabus PDFs for registered courses, downloaded only when they change and
  stored in the database.
- On-device captcha solving (`sastrakit-captcha`) with an embedded ONNX model
  running on `tract`.
- SQLite storage (`sastrakit-storage`) with migrations, content-hash skipping
  and change sets.
- OS-backed credential vault (`sastrakit-vault`): AES-256-GCM, with the key in
  the OS keyring or Android Keystore.
- Public `sastra.edu` scraper: academic updates, news and events, calendar,
  curriculum and faculty.

### Security

- TLS certificate verification is always on; portal requests are pinned to
  SASTRA's host.
- Passwords and session cookies are redacted from `Debug` output and stored
  only as ciphertext.

[1.0.1]: https://github.com/Opennet-sastra/sastrakit/releases/tag/v1.0.1
[1.0.0]: https://github.com/Opennet-sastra/sastrakit/releases/tag/v1.0.0
