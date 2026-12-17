mod ui;
mod io;
mod drives;
mod checker;
mod i18n;

use anyhow::Result;
use tracing::{info, warn, error, Level};
use tracing_subscriber::FmtSubscriber;

fn main() -> Result<()> {
    // Initialize the internationalization system
    i18n::init();

    // Initialize the logging system (tracing)
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .without_time()
        .finish();

    tracing::subscriber::set_global_default(subscriber)
        .expect("Failed to initialize logging subscriber");

    // Display safety warning to the user
    println!("{}", i18n::Msg::SecurityWarningTitle.get());
    println!("{}", i18n::Msg::SecurityWarningLine1.get());
    println!("{}", i18n::Msg::SecurityWarningLine2.get());
    println!("{}", i18n::Msg::SecurityWarningLine3.get());
    println!("{}", i18n::Msg::SecurityWarningLine4.get());
    println!("{}", i18n::Msg::SecurityWarningLine5.get());
    println!("{}", i18n::Msg::SecurityWarningDivider.get());

    let config = ui::run_interactive_menu()?;

    println!("{}", i18n::Msg::FinalConfig.get());
    println!("{}", i18n::final_config_device(&config.target_device));
    println!("{}", i18n::final_config_points(config.num_points));

    info!("{}", i18n::Msg::OpeningDevice.get());
    let mut device = match io::BlockDevice::open(&config.target_device) {
        Ok(dev) => dev,
        Err(e) => {
            error!("{}", i18n::error_opening_device(&e));
            return Err(e);
        }
    };

    let size_bytes = device.size().unwrap_or(0);
    let size_gb = size_bytes as f64 / 1_000_000_000.0;
    info!("{}", i18n::detected_capacity(size_gb));

    info!("{}", i18n::Msg::StartingSpotCheck.get());
    let report = checker::run_spot_check(&mut device, config.num_points)?;

    println!("{}", i18n::Msg::ReportTitle.get());
    println!("{}", i18n::report_success(report.successful_points, report.total_points));
    println!("{}", i18n::report_failed(report.failed_points));
    println!("{}", i18n::report_error(report.error_points));

    if report.failed_points > 0 {
        let true_cap_gb = report.true_capacity as f64 / 1_000_000_000.0;
        warn!("{}", i18n::Msg::AlertFakeDevice.get());
        warn!("{}", i18n::alert_true_capacity(true_cap_gb));
    } else if report.error_points > 0 {
        warn!("{}", i18n::Msg::AlertIncomplete.get());
    } else {
        info!("{}", i18n::Msg::AlertLegit.get());
    }

    Ok(())
}
