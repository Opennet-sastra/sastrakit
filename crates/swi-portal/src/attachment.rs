//! Portal attachments (syllabus PDFs, the virtual ID card): path rules and response validation. Pure functions; the
//! request itself goes through [`PortalClient::download_attachment`](crate::PortalClient).

use crate::engine::{self, PageState};
use swi_core::{Error, HttpResponse, Result};

/// Name used in errors.
const PAGE: &str = "attachment";

/// The printable virtual ID card (`academy/report/PrintVirtualIDCard.jsp`): a plain GET that
/// answers with the signed-in student's card as a PDF. Fetched through
/// [`PortalClient::download_virtual_id_card`](crate::PortalClient::download_virtual_id_card).
pub const VIRTUAL_ID_CARD_PATH: &str = "academy/report/PrintVirtualIDCard.jsp";

/// Largest file accepted. Syllabus PDFs are a few hundred KiB; this only stops a runaway body.
pub const MAX_ATTACHMENT_BYTES: usize = 32 * 1024 * 1024;

/// A downloaded attachment.
#[derive(Clone, PartialEq, Eq)]
pub struct Attachment {
    /// Normalized path that was requested (`attachment/<id>`).
    pub path: String,
    /// The id part of the path; changes when the portal gets a new upload.
    pub id: String,
    /// File name from `Content-Disposition`, when the portal sent one.
    pub file_name: Option<String>,
    /// The PDF bytes (starts with `%PDF-`).
    pub content: Vec<u8>,
}

impl std::fmt::Debug for Attachment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Attachment")
            .field("path", &self.path)
            .field("file_name", &self.file_name)
            .field("id", &self.id)
            .field("bytes", &self.content.len())
            .finish()
    }
}

/// Normalize a syllabus link (`attachment/<id>` or `../attachment/<id>`) to a path under the
/// portal base. Anything that is not an attachment path is a caller bug, not a portal problem.
pub fn normalize_path(link: &str) -> Result<(String, String)> {
    let trimmed = link.trim();
    let mut rest = trimmed;
    while let Some(r) = rest.strip_prefix("../").or_else(|| rest.strip_prefix("./")) {
        rest = r;
    }
    let rest = rest.trim_start_matches('/');
    let id = rest.strip_prefix("attachment/").unwrap_or_default();
    let safe = !id.is_empty()
        && !id.contains("..")
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '~' | '%'));
    if safe {
        Ok((format!("attachment/{id}"), id.to_owned()))
    } else {
        Err(Error::Configuration(
            "not an attachment path (expected attachment/<id>)".into(),
        ))
    }
}

/// Turn the final response of an attachment GET into an [`Attachment`].
///
/// A PDF is recognised by its magic number first (cheap, and avoids decoding megabytes as
/// text). Anything else is classified like a page: the login form or an empty 404 is
/// [`Error::SessionExpired`]; other bodies mean the file is gone or the portal changed.
pub fn validate(path: &str, id: &str, response: &HttpResponse) -> Result<Attachment> {
    if response.status == 200 && response.body.starts_with(b"%PDF-") {
        if response.body.len() > MAX_ATTACHMENT_BYTES {
            return Err(engine::parse_error(PAGE, "file larger than the size limit"));
        }
        return Ok(Attachment {
            path: path.to_owned(),
            id: id.to_owned(),
            file_name: response.header("content-disposition").and_then(file_name),
            content: response.body.clone(),
        });
    }
    match engine::classify(response.status, &response.body) {
        PageState::SessionExpired => Err(Error::SessionExpired),
        PageState::NotFound => Err(engine::layout_changed(PAGE, "HTTP 404 (file not found)")),
        PageState::Unexpected(s) => Err(engine::layout_changed(
            PAGE,
            &format!("unexpected HTTP {s}"),
        )),
        PageState::Ok => Err(engine::layout_changed(PAGE, "response is not a PDF")),
    }
}

/// `filename="x.pdf"` / `filename=x.pdf` from a `Content-Disposition` value. Path separators
/// are dropped so the name is safe to show or use as a file name.
fn file_name(value: &str) -> Option<String> {
    let lower = value.to_ascii_lowercase();
    let at = lower.find("filename=")? + "filename=".len();
    let raw = value[at..].split(';').next()?.trim().trim_matches('"');
    let name = raw.rsplit(['/', '\\']).next()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resp(status: u16, headers: &[(&str, &str)], body: &[u8]) -> HttpResponse {
        HttpResponse {
            status,
            headers: headers
                .iter()
                .map(|(k, v)| ((*k).into(), (*v).into()))
                .collect(),
            body: body.to_vec(),
        }
    }

    #[test]
    fn paths_normalize_and_reject_everything_else() {
        assert_eq!(
            normalize_path("../attachment/123").unwrap().0,
            "attachment/123"
        );
        assert_eq!(
            normalize_path(" attachment/ab-1.pdf ").unwrap().1,
            "ab-1.pdf"
        );
        for bad in [
            "",
            "attachment/",
            "academy/x.jsp",
            "attachment/../etc",
            "http://evil/attachment/1",
            "attachment/a b",
            "attachment/1?x=1",
        ] {
            assert!(normalize_path(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn pdf_is_accepted_with_its_file_name() {
        let r = resp(
            200,
            &[(
                "content-disposition",
                r#"attachment; filename="C:\x\CSE307R01.pdf""#,
            )],
            b"%PDF-1.7 data",
        );
        let a = validate("attachment/9", "9", &r).unwrap();
        assert_eq!(a.file_name.as_deref(), Some("CSE307R01.pdf"));
        assert_eq!(a.content, b"%PDF-1.7 data");
    }

    #[test]
    fn login_form_and_empty_404_mean_session_expired() {
        let login = resp(
            200,
            &[],
            br#"<form id="frmLogin"><input name="txtRegNumber">"#,
        );
        assert_eq!(
            validate("attachment/9", "9", &login).unwrap_err(),
            Error::SessionExpired
        );
        assert_eq!(
            validate("attachment/9", "9", &resp(404, &[], b"")).unwrap_err(),
            Error::SessionExpired
        );
    }

    #[test]
    fn html_that_is_not_a_pdf_is_a_layout_change_not_stored_data() {
        let e = validate(
            "attachment/9",
            "9",
            &resp(200, &[], b"<html>maintenance</html>"),
        )
        .unwrap_err();
        assert!(matches!(e, Error::LayoutChanged { .. }));
        let e = validate("attachment/9", "9", &resp(404, &[], b"not found")).unwrap_err();
        assert!(matches!(e, Error::LayoutChanged { .. }));
    }

    #[test]
    fn file_name_parsing() {
        assert_eq!(
            file_name("attachment; filename=a.pdf; size=3").as_deref(),
            Some("a.pdf")
        );
        assert_eq!(file_name("inline"), None);
        assert_eq!(file_name(r#"x; filename="""#), None);
    }
}
