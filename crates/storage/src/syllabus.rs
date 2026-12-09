//! Syllabus PDFs stored as BLOBs (migration 0007).
//!
//! The portal publishes one PDF per course. They change rarely (about once a semester), so the
//! app reads them from here and only re-downloads a file when the portal's attachment id for
//! the course differs from the stored one ([`Store::syllabus_index`] is the cheap lookup for
//! that; it never loads the content).

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::error::Result;
use crate::store::Store;
use crate::util::{now, query_vec};

/// A freshly downloaded syllabus, ready to store.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyllabusPdfRecord {
    /// Exact portal course code, e.g. `CSE307R01`.
    pub course_code: String,
    /// Portal attachment id behind the syllabus link (`attachment/<id>`).
    pub attachment_id: String,
    /// File name as the portal shows it.
    pub file_name: Option<String>,
    /// The PDF bytes.
    pub content: Vec<u8>,
}

/// What [`Store::upsert_syllabus`] did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SyllabusChange {
    /// First syllabus stored for this course.
    Inserted,
    /// The content differs from what was stored; the old PDF was replaced.
    Updated,
    /// Same bytes as stored (only the attachment id / fetch time were refreshed).
    Unchanged,
}

/// A stored syllabus without its content (cheap to list).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyllabusMeta {
    pub course_code: String,
    pub attachment_id: String,
    pub file_name: Option<String>,
    /// Lowercase hex SHA-256 of the content.
    pub sha256: String,
    pub size: u64,
    /// 1 for the first download, +1 each time the content changed.
    pub revision: u32,
    pub fetched_at: i64,
}

/// A stored syllabus with its PDF bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SyllabusPdfView {
    pub meta: SyllabusMeta,
    pub content: Vec<u8>,
}

fn meta_from_row(r: &rusqlite::Row<'_>) -> rusqlite::Result<SyllabusMeta> {
    Ok(SyllabusMeta {
        course_code: r.get(0)?,
        attachment_id: r.get(1)?,
        file_name: r.get(2)?,
        sha256: r.get(3)?,
        size: u64::try_from(r.get::<_, i64>(4)?).unwrap_or(0),
        revision: u32::try_from(r.get::<_, i64>(5)?).unwrap_or(1),
        fetched_at: r.get(6)?,
    })
}

const META_COLUMNS: &str =
    "course_code, attachment_id, file_name, sha256, size, revision, fetched_at";

impl Store {
    /// Store a syllabus PDF, replacing the course's previous one. The hash is computed here, not
    /// taken from the caller. An empty `content` is rejected by the schema.
    pub fn upsert_syllabus(&self, record: &SyllabusPdfRecord) -> Result<SyllabusChange> {
        let sha = format!("{:x}", Sha256::digest(&record.content));
        let size = i64::try_from(record.content.len()).unwrap_or(i64::MAX);
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let previous: Option<String> = tx
            .query_row(
                "SELECT sha256 FROM syllabus_pdfs WHERE course_code = ?1",
                [&record.course_code],
                |r| r.get(0),
            )
            .optional()?;
        let change =
            match previous.as_deref() {
                None => {
                    tx.execute(
                        "INSERT INTO syllabus_pdfs
                         (course_code, attachment_id, file_name, content, sha256, size, fetched_at)
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                        params![
                            record.course_code,
                            record.attachment_id,
                            record.file_name,
                            record.content,
                            sha,
                            size,
                            now()
                        ],
                    )?;
                    SyllabusChange::Inserted
                }
                Some(old) if old == sha => {
                    tx.execute(
                    "UPDATE syllabus_pdfs SET attachment_id = ?2, file_name = ?3, fetched_at = ?4
                     WHERE course_code = ?1",
                    params![record.course_code, record.attachment_id, record.file_name, now()],
                )?;
                    SyllabusChange::Unchanged
                }
                Some(_) => {
                    tx.execute(
                        "UPDATE syllabus_pdfs SET attachment_id = ?2, file_name = ?3, content = ?4,
                         sha256 = ?5, size = ?6, revision = revision + 1, fetched_at = ?7
                     WHERE course_code = ?1",
                        params![
                            record.course_code,
                            record.attachment_id,
                            record.file_name,
                            record.content,
                            sha,
                            size,
                            now()
                        ],
                    )?;
                    SyllabusChange::Updated
                }
            };
        tx.commit()?;
        Ok(change)
    }

    /// The stored syllabus of one course, with its PDF bytes. Never touches the network.
    pub fn syllabus_pdf(&self, course_code: &str) -> Result<Option<SyllabusPdfView>> {
        Ok(self
            .conn()
            .query_row(
                &format!(
                    "SELECT {META_COLUMNS}, content FROM syllabus_pdfs WHERE course_code = ?1"
                ),
                [course_code],
                |r| {
                    Ok(SyllabusPdfView {
                        meta: meta_from_row(r)?,
                        content: r.get(7)?,
                    })
                },
            )
            .optional()?)
    }

    /// Every stored syllabus without its content, ordered by course code.
    pub fn syllabus_index(&self) -> Result<Vec<SyllabusMeta>> {
        let conn = self.conn();
        query_vec(
            &conn,
            &format!("SELECT {META_COLUMNS} FROM syllabus_pdfs ORDER BY course_code"),
            [],
            meta_from_row,
        )
    }

    /// Courses of `semester` (the student's current one; `None` = their highest registered
    /// semester) that have a syllabus link but no stored PDF: `(course code, link)`. With
    /// `include_stored` the courses that already have a PDF are listed too.
    ///
    /// This is the whole refresh rule: a course code seen before is never listed again, so a
    /// refresh within a semester finds nothing to download, and a new semester's new codes are
    /// exactly what comes back.
    pub fn syllabus_wanted(
        &self,
        student: crate::views::StudentId,
        semester: Option<u8>,
        include_stored: bool,
    ) -> Result<Vec<(String, String)>> {
        let conn = self.conn();
        query_vec(
            &conn,
            "SELECT DISTINCT c.code, c.syllabus_url
             FROM enrollments e JOIN courses c ON c.id = e.course_id
             WHERE e.student_id = ?1 AND e.registered = 1 AND c.syllabus_url IS NOT NULL
               AND e.semester_no IS coalesce(?2, (SELECT max(semester_no) FROM enrollments
                                                  WHERE student_id = ?1 AND registered = 1))
               AND (?3 OR NOT EXISTS (SELECT 1 FROM syllabus_pdfs p WHERE p.course_code = c.code))
             ORDER BY c.code",
            params![student.0, semester, include_stored],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    }

    /// Forget one course's syllabus. Returns whether a row existed.
    pub fn delete_syllabus(&self, course_code: &str) -> Result<bool> {
        Ok(self.conn().execute(
            "DELETE FROM syllabus_pdfs WHERE course_code = ?1",
            [course_code],
        )? > 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(code: &str, att: &str, bytes: &[u8]) -> SyllabusPdfRecord {
        SyllabusPdfRecord {
            course_code: code.into(),
            attachment_id: att.into(),
            file_name: Some(format!("{code}.pdf")),
            content: bytes.to_vec(),
        }
    }

    #[test]
    fn insert_then_read_back_the_same_bytes() {
        let store = Store::open_in_memory().unwrap();
        let pdf = b"%PDF-1.4 \x00\xff\x80 binary";
        assert_eq!(
            store.upsert_syllabus(&rec("CSE307R01", "9", pdf)).unwrap(),
            SyllabusChange::Inserted
        );
        let got = store.syllabus_pdf("CSE307R01").unwrap().unwrap();
        assert_eq!(got.content, pdf);
        assert_eq!(got.meta.size, pdf.len() as u64);
        assert_eq!(got.meta.revision, 1);
        assert_eq!(got.meta.sha256.len(), 64);
        assert_eq!(store.syllabus_pdf("NOPE").unwrap(), None);
    }

    #[test]
    fn same_bytes_are_unchanged_and_new_bytes_bump_the_revision() {
        let store = Store::open_in_memory().unwrap();
        store
            .upsert_syllabus(&rec("MAT101R01", "1", b"%PDF-a"))
            .unwrap();
        // Re-uploaded under a new attachment id but identical content.
        assert_eq!(
            store
                .upsert_syllabus(&rec("MAT101R01", "2", b"%PDF-a"))
                .unwrap(),
            SyllabusChange::Unchanged
        );
        let m = &store.syllabus_index().unwrap()[0];
        assert_eq!((m.attachment_id.as_str(), m.revision), ("2", 1));
        assert_eq!(
            store
                .upsert_syllabus(&rec("MAT101R01", "3", b"%PDF-b"))
                .unwrap(),
            SyllabusChange::Updated
        );
        let got = store.syllabus_pdf("MAT101R01").unwrap().unwrap();
        assert_eq!(
            (got.meta.revision, got.content.as_slice()),
            (2, &b"%PDF-b"[..])
        );
    }

    #[test]
    fn index_omits_content_and_is_sorted_and_delete_works() {
        let store = Store::open_in_memory().unwrap();
        store.upsert_syllabus(&rec("B2", "1", b"%PDF-x")).unwrap();
        store.upsert_syllabus(&rec("A1", "2", b"%PDF-y")).unwrap();
        let codes: Vec<_> = store
            .syllabus_index()
            .unwrap()
            .into_iter()
            .map(|m| m.course_code)
            .collect();
        assert_eq!(codes, ["A1", "B2"]);
        assert!(store.delete_syllabus("A1").unwrap());
        assert!(!store.delete_syllabus("A1").unwrap());
    }

    fn course(code: &str, link: Option<&str>) -> crate::CourseRow {
        crate::CourseRow {
            course_code: code.into(),
            syllabus_url: link.map(Into::into),
            ..Default::default()
        }
    }

    fn register(store: &Store, s: crate::StudentId, sem: u8, rows: &[crate::CourseRow]) {
        let hash = crate::content_hash(rows).unwrap();
        store.replace_courses(s, Some(sem), rows, &hash).unwrap();
    }

    #[test]
    fn only_new_course_codes_of_the_current_semester_are_wanted() {
        let store = Store::open_in_memory().unwrap();
        let s = store
            .upsert_student(&crate::StudentRecord {
                reg_number: "1".into(),
                current_semester: Some(5),
                ..Default::default()
            })
            .unwrap();
        register(&store, s, 4, &[course("OLD401", Some("attachment/1"))]);
        register(
            &store,
            s,
            5,
            &[
                course("CSE501", Some("attachment/2")),
                course("MAT501", Some("attachment/3")),
                course("NOLINK", None),
            ],
        );
        let wanted = |include| store.syllabus_wanted(s, Some(5), include).unwrap();
        // Semester 4 is not "this semester"; a course without a link cannot be fetched.
        assert_eq!(
            wanted(false),
            [
                ("CSE501".into(), "attachment/2".into()),
                ("MAT501".into(), "attachment/3".into())
            ]
        );
        store
            .upsert_syllabus(&rec("CSE501", "2", b"%PDF-1"))
            .unwrap();
        // A stored code is never listed again, however often the courses are re-synced.
        register(
            &store,
            s,
            5,
            &[
                course("CSE501", Some("attachment/2")),
                course("MAT501", Some("attachment/3")),
            ],
        );
        assert_eq!(wanted(false), [("MAT501".into(), "attachment/3".into())]);
        assert_eq!(wanted(true).len(), 2);
        // Semester over: the next semester's new codes are exactly what is wanted.
        register(&store, s, 6, &[course("CSE601", Some("attachment/9"))]);
        assert_eq!(
            store.syllabus_wanted(s, Some(6), false).unwrap(),
            [("CSE601".into(), "attachment/9".into())]
        );
        // Unknown current semester falls back to the highest registered one.
        assert_eq!(store.syllabus_wanted(s, None, false).unwrap().len(), 1);
    }

    #[test]
    fn empty_content_is_rejected() {
        let store = Store::open_in_memory().unwrap();
        assert!(store.upsert_syllabus(&rec("X", "1", b"")).is_err());
    }
}
