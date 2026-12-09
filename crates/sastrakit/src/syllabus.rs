//! Syllabus PDFs: downloaded once per course code, then served from the local database.
//!
//! **Refresh rule.** A syllabus is downloaded only when its course code has no stored PDF. The
//! portal replaces the course list when a semester ends, so new codes mean a new semester and
//! exactly those PDFs are fetched; opening the app, pulling to refresh or re-syncing the same
//! semester finds nothing missing and makes **no network request at all** (the links come from
//! the `Courses` sync, which stores them with the course). [`Sastrakit::sync`] runs this after a
//! real `Courses` sync; [`Sastrakit::sync_syllabi`] with `force = true` re-downloads the current
//! semester's files on demand, for the rare file replaced under an unchanged code.
//!
//! Reads ([`Sastrakit::syllabus_pdf`], [`Sastrakit::syllabus_index`]) never touch the network.

use sastrakit_storage::{SyllabusChange, SyllabusMeta, SyllabusPdfRecord, SyllabusPdfView};
use serde::Serialize;
use swi_core::{Error as PortalError, PortalKind};

use crate::{Result, Sastrakit};

/// Outcome of one syllabus sync.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SyllabusReport {
    /// Course codes whose PDF was downloaded and stored for the first time.
    pub downloaded: Vec<String>,
    /// Course codes re-downloaded (`force`) whose content actually changed.
    pub updated: Vec<String>,
    /// Course codes whose download failed, with the reason. Stored PDFs are untouched; the
    /// next sync tries these codes again.
    pub failed: Vec<(String, String)>,
}

impl Sastrakit {
    /// Download the current semester's syllabi that are not stored yet (all of them with
    /// `force`). Serialised with [`sync`](Self::sync). Needs a signed-in account; with nothing
    /// missing it returns an empty report without any network use. Failures of single files are
    /// in the report, not an `Err`.
    pub async fn sync_syllabi(&self, force: bool) -> Result<SyllabusReport> {
        let _running = self.inner.sync_lock.lock().await;
        self.fetch_missing_syllabi(force).await
    }

    /// [`sync_syllabi`](Self::sync_syllabi) without taking the sync lock (the caller holds it).
    pub(crate) async fn fetch_missing_syllabi(&self, force: bool) -> Result<SyllabusReport> {
        let student = self.require_student()?;
        let mut report = SyllabusReport::default();
        let mut relogged = false;
        loop {
            let semester = self
                .inner
                .store
                .students()?
                .into_iter()
                .find(|s| s.id == student)
                .and_then(|s| s.current_semester);
            // Recomputed on a retry, so files stored before a session expiry are not repeated.
            let wanted = self
                .inner
                .store
                .syllabus_wanted(student, semester, force && !relogged)?;
            if wanted.is_empty() {
                return Ok(report);
            }
            match self.download_all(&wanted, &mut report).await {
                Err(PortalError::SessionExpired) if !relogged => {
                    log::info!("session expired during syllabus sync, logging in again");
                    relogged = true;
                    self.drop_session(PortalKind::Student);
                }
                other => return Ok(other.map(|()| report)?),
            }
        }
    }

    async fn download_all(
        &self,
        wanted: &[(String, String)],
        report: &mut SyllabusReport,
    ) -> swi_core::Result<()> {
        let client = self.client(PortalKind::Student);
        let session = self.session_for(PortalKind::Student).await?;
        for (code, link) in wanted {
            let file = match client.download_attachment(&session, link).await {
                Ok(file) => file,
                // A dead session ends the run so the caller can log in again and retry.
                Err(PortalError::SessionExpired) => return Err(PortalError::SessionExpired),
                Err(e) => {
                    log::warn!("syllabus download for {code} failed: {e}");
                    report.failed.push((code.clone(), e.to_string()));
                    continue;
                }
            };
            let record = SyllabusPdfRecord {
                course_code: code.clone(),
                attachment_id: file.id,
                file_name: file.file_name,
                content: file.content,
            };
            match self.inner.store.upsert_syllabus(&record) {
                Ok(SyllabusChange::Inserted) => report.downloaded.push(code.clone()),
                Ok(SyllabusChange::Updated) => report.updated.push(code.clone()),
                Ok(SyllabusChange::Unchanged) => {}
                Err(e) => {
                    log::warn!("storing syllabus for {code} failed: {e}");
                    report.failed.push((code.clone(), e.to_string()));
                }
            }
        }
        Ok(())
    }

    /// The stored syllabus PDF of a course (exact portal code), or `None` if not downloaded.
    /// Never touches the network.
    pub fn syllabus_pdf(&self, course_code: &str) -> Result<Option<SyllabusPdfView>> {
        Ok(self.inner.store.syllabus_pdf(course_code)?)
    }

    /// Every stored syllabus without its bytes. Never touches the network.
    pub fn syllabus_index(&self) -> Result<Vec<SyllabusMeta>> {
        Ok(self.inner.store.syllabus_index()?)
    }
}
