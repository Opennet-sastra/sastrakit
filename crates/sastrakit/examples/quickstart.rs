//! The README quick start: log in, sync, and read attendance and syllabi from the local database.
//!
//! ```text
//! SWI_REG_NO=... SWI_PASSWORD=... cargo run -p sastrakit --example quickstart --features os-vault
//! ```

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
