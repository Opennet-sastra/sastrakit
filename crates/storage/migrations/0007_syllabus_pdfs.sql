-- 0007: syllabus PDFs kept inside the database (additive only).
--
-- One row per course code (the exact portal form, e.g. 'CSE307R01'; the same code in several
-- semesters shares one syllabus). `attachment_id` is the portal's id of the file behind the
-- course's syllabus link: a new upload gets a new id, so comparing ids is the cheap "did the
-- syllabus change?" test and the PDF is only downloaded when it differs. `sha256` is the
-- content check; `revision` counts how many times the content actually changed.
-- No foreign key to `courses`: a catalogue refresh must not delete downloaded syllabi.

CREATE TABLE syllabus_pdfs (
    id            INTEGER PRIMARY KEY,
    course_code   TEXT NOT NULL UNIQUE,
    attachment_id TEXT NOT NULL,
    file_name     TEXT,
    content       BLOB NOT NULL CHECK (length(content) > 0),
    sha256        TEXT NOT NULL CHECK (length(sha256) = 64),
    size          INTEGER NOT NULL CHECK (size > 0),
    revision      INTEGER NOT NULL DEFAULT 1 CHECK (revision >= 1),
    fetched_at    INTEGER NOT NULL DEFAULT (unixepoch())
) STRICT;
