# Architecture

sastrakit is a Rust workspace. Everything runs on the user's device: there are
no servers, and nothing leaves the device except requests to SASTRA's own
portal and public website.

## Layers

```text
            ┌──────────────────────────── sastrakit (facade) ───────────────────────────┐
 app  ───►  │ Sastrakit::open · login · sync() + events · typed reads · syllabi · logout │
            └───────┬──────────────────────────────┬─────────────────────────┬──────────┘
                    │                              │                         │
               swi-portal                  sastrakit-storage          sastrakit-scraper
          student + parent portals        SQLite: schema, migrations,  public sastra.edu site:
          login, page engine, parsers     typed writes and reads       news, calendar, curriculum
                    │                              │                         │
                 swi-core                  sastrakit-vault (optional)  sastrakit-domain
     Error, FetchResult, Session, traits   AES-256-GCM, key in the     public-site types
                                           OS keyring / Android Keystore
                                                                      sastrakit-captcha
                                                                      on-device OCR (tract)
```

| Crate | Path | Role |
|---|---|---|
| `sastrakit` | `crates/sastrakit` | The one crate an app depends on. Wires scrape → store, runs the prioritised sync, emits change events, serves offline reads. |
| `swi-portal` | `crates/swi-portal` | Read-only client for the SWI student portal and the parent portal. Pages are parsed into typed structs; nothing is stored here. |
| `swi-core` | `crates/swi-core` | Contracts only: errors, `FetchResult`, `Session`, `Credentials`, and the `HttpClient` / `CaptchaSolver` traits. No networking, no HTML. |
| `sastrakit-storage` | `crates/storage` | SQLite via `rusqlite` (bundled). Owns the schema and migrations, typed writes and reads, and the `Vault` trait. Knows nothing about HTTP. |
| `sastrakit-vault` | `crates/vault` | `OsVault`, the default `Vault`: envelope encryption with the data key in OS secure storage. Enabled by the `os-vault` feature of `sastrakit`. |
| `sastrakit-scraper` | `crates/scraper` | Clients and parsers for the public `sastra.edu` website (no login). |
| `sastrakit-domain` | `crates/domain` | Data types and errors for the public-site scraper. No I/O. |
| `sastrakit-captcha` | `crates/captcha` | Solves the portal captcha with an embedded ONNX model running on `tract`. Plug it in as a `CaptchaSolver`. |

## Data flow

1. **Open.** `Sastrakit::open(config, vault, solver)` opens (or creates)
   `data_dir/sastrakit.db` and restores the signed-in account, so cached data
   can be shown immediately.
2. **Log in.** `login(reg_no, password)` fetches the captcha, asks the
   `CaptchaSolver` for the answer and posts the login form. The password and
   the serialized session are sealed by the `Vault` before they are stored.
3. **Sync.** `sync()` fetches every resource in `SYNC_PRIORITY` order. Each
   page goes through the page engine (below), is written to SQLite in one
   transaction, and produces a `ChangeSet`. Sources fail independently; an
   expired session is renewed silently with the stored password. When the
   student portal is down or its login fails, resources the parent portal
   also serves fall back to it (if a date of birth was set with
   `set_parent_dob`).
4. **Events.** `subscribe()` streams `Event`s: resource updated or failed,
   credentials invalid, online or offline, sync finished.
5. **Read.** Typed reads (`attendance_summary()`, `internal_marks()`,
   `grades()`, `syllabus_pdf()`, ...) only read the database and never touch
   the network.
6. **Log out.** `logout()` ends the portal session and wipes the database.

## Portals

| Portal | Base path | Secret | Notes |
|---|---|---|---|
| Student (SWI) | `/sastrapwi/` | password | Primary source. |
| Parent | `/sastraparentweb/` | date of birth as `DDMMYYYY` | Same login form and captcha, its own session. Used as a fallback. |

Requests are pinned to the portal host and the client is read-only: the only
non-login `POST` is the hostel attendance date form. TLS certificate
verification is always on.

## Page engine rules (`swi-portal`)

1. Check the HTTP status before parsing. An empty 404, or the login form,
   means `SessionExpired`.
2. Check the structural markers first. If they are missing, the result is
   `LayoutChanged`, never an empty list.
3. A structurally valid page with zero rows gives `FetchResult::Empty`.
4. Each page module exposes a pure `parse(html) -> FetchResult<T>` (unit
   tested against sanitized HTML) and a `fetch(&client, &session)`.
5. Dates become `NaiveDate`, times `NaiveTime`, money integer paise. Key
   fields keep their raw text (`Raw<T>`).
6. The course code is the join key. The exact portal form is kept, and a
   `base_code` is derived (`CSE307R01` → `CSE307`, `MAT101-A` → `MAT101`).

## Storage

SQLite (bundled, so Android gets `STRICT` tables and `unixepoch()`). Every
connection sets `foreign_keys=ON`, `journal_mode=WAL`, `synchronous=NORMAL`,
`busy_timeout=5s` and `secure_delete=ON`. Migrations in
`crates/storage/migrations/` are append-only, embedded with `include_str!`,
tracked with `PRAGMA user_version` and run in one transaction each. A
database written by a newer build is refused (`SchemaTooNew`).

**Conventions.** Dates are `YYYY-MM-DD`, times `HH:MM`, instants unix
seconds (UTC), money integer paise. All tables are `STRICT`.

**Tables.**

| Section | Tables | Written by |
|---|---|---|
| A. Identity and sync | `students`, `credentials` (ciphertext only), `sync_state`, `change_events` | sync |
| B. Catalogue | `courses`, `faculty`, `period_times`, `files`, `syllabus_pdfs` | sync |
| C. Academics | `enrollments`, `attendance_summary`, `attendance_logs`, `attendance_monthly`, `internal_marks`, `grades`, `grade_scale`, `semester_results`, `timetable_slots`, `exam_schedules`, `end_sem_assessments`, `arrears`, `mentors` | sync |
| D. Hostel and mess | `hostel_allocations`, `hostel_logs`, `mess_menu` | sync |
| E. Fees | `fee_dues`, `payment_receipts` | sync |
| F. Public site | `announcements`, `calendar_events`, `programs`, `curriculum_courses` | sync |
| G. User data | `user_settings`, `user_attendance_overrides`, `user_grade_scenarios`, `user_scenario_items` | the app only; a re-scrape never touches it |

**Write semantics.** Each `replace_<resource>` takes the parsed rows and a
content hash. An unchanged hash only touches `sync_state`. Otherwise the
store diffs the stored rows by natural key, replaces the rows in scope and
returns a `ChangeSet` (inserted, changed, removed keys). Change events are
recorded for marks, grades, semester results, exams, fees, receipts,
announcements and calendar, and never on the first successful sync (the
baseline). Semester-scoped resources replace only the given semester's rows.
A failed sync never deletes data. `Store::wipe()` deletes everything except
the static grade scale; it is what logout calls.

**Syllabus PDFs** are stored inside the database (`syllabus_pdfs`), one row
per course code. The portal's attachment id is compared first, so a PDF is
only downloaded when it changed; `sha256` and `revision` track the content.

## Credential vault (`sastrakit-vault`)

* `OsVault` implements `Vault` with envelope encryption: a random 32-byte
  data key seals each secret with AES-256-GCM (fresh 12-byte nonce, key
  alias bound as associated data).
* The data key lives in OS secure storage: the keyring on Linux (Secret
  Service, kernel keyutils fallback), Windows and macOS. On Android it is
  wrapped by a non-exportable `AndroidKeyStore` key.
* Threat model: it protects the database at rest (copies, backups, other
  apps). It does not defend against malware running as the same user or a
  rooted device with the keystore unlocked. Losing the key makes stored
  credentials unreadable, so an app treats a decrypt error as "log in again".

## Manual verification

These examples talk to the live portal with your own account. They print to
your terminal and store nothing in the repository.

* `cargo run -p sastrakit --example sync`: log in, sync, print every event and the stored data.
* `cargo run -p swi-portal --example fetch -- <page|all>`: print parsed pages as JSON.
* `cargo run -p swi-portal --example capture`: save raw page HTML to
  `$SASTRAKIT_CAPTURE_DIR` (default `~/.sastrakit-captures`, outside the
  repository). Captures contain personal data: never commit them.
