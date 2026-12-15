//! The virtual ID card: the portal's printable card for the signed-in student, as a PDF.
//!
//! Always a network request and **nothing is stored**: the card holds the student's photo and
//! personal details, so keeping a copy (and where) is the app's decision. The download uses the
//! same session as syncs and is serialised with them.

use swi_core::{Error as PortalError, PortalKind};

use crate::{Result, Sastrakit};

/// A downloaded virtual ID card.
#[derive(Clone, PartialEq, Eq)]
pub struct VirtualIdCard {
    /// File name from `Content-Disposition`, when the portal sent one.
    pub file_name: Option<String>,
    /// The PDF bytes (starts with `%PDF-`).
    pub content: Vec<u8>,
}

impl std::fmt::Debug for VirtualIdCard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VirtualIdCard")
            .field("file_name", &self.file_name)
            .field("bytes", &self.content.len())
            .finish()
    }
}

impl Sastrakit {
    /// Download the signed-in student's virtual ID card from the student portal. Needs a
    /// signed-in account; logs in again once if the session has expired. An answer that is not
    /// a PDF is [`Error::Portal`](crate::Error::Portal) with `LayoutChanged`.
    pub async fn virtual_id_card(&self) -> Result<VirtualIdCard> {
        self.require_student()?;
        let _running = self.inner.sync_lock.lock().await;
        let mut relogged = false;
        loop {
            match self.download_id_card().await {
                Err(PortalError::SessionExpired) if !relogged => {
                    log::info!("session expired fetching the ID card, logging in again");
                    relogged = true;
                    self.drop_session(PortalKind::Student);
                }
                other => {
                    let file = other?;
                    return Ok(VirtualIdCard {
                        file_name: file.file_name,
                        content: file.content,
                    });
                }
            }
        }
    }

    async fn download_id_card(&self) -> swi_core::Result<swi_portal::attachment::Attachment> {
        let session = self.session_for(PortalKind::Student).await?;
        self.client(PortalKind::Student)
            .download_virtual_id_card(&session)
            .await
    }
}
