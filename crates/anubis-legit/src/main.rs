mod ui;

use anubis_i18n::t;
use anubis_legit::{checker, io};
use indicatif::{ProgressBar, ProgressStyle};

use anyhow::Result;
use tracing::{Level, error, info, warn};
use tracing_subscriber::FmtSubscriber;

fn main() -> Result<()> {
    // Initialize the internationalization system
    anubis_i18n::init();

    // Initialize the logging system (tracing)
    let subscriber = FmtSubscriber::builder()
        .with_max_level(Level::INFO)
        .with_target(false)
        .without_time()
        .finish();

    tracing::subscriber::set_global_default(subscriber)
        .expect("Failed to initialize logging subscriber");

    // Display safety warning to the user
    println!("{}", t!("legit.cli.security.title"));
    println!("{}", t!("legit.cli.security.line1"));
    println!("{}", t!("legit.cli.security.line2"));
    println!("{}", t!("legit.cli.security.line3"));
    println!("{}", t!("legit.cli.security.line4"));
    println!("{}", t!("legit.cli.security.line5"));
    println!("{}", t!("legit.cli.security.divider"));

    let config = ui::run_interactive_menu()?;

    println!("{}", t!("legit.cli.final_config"));
    println!(
        "{}",
        t!(
            "legit.cli.final_config.device",
            device = config.target.path()
        )
    );
    println!(
        "{}",
        t!("legit.cli.final_config.points", points = config.num_points)
    );

    info!("{}", t!("legit.cli.opening_device"));
    let opened = match &config.target {
        ui::Target::Disk(disk) => io::BlockDevice::open_disk(disk),
        ui::Target::Path(path) => io::BlockDevice::open(path),
    };
    let mut device = match opened {
        Ok(dev) => dev,
        Err(e) => {
            error!(
                "{}",
                t!("legit.cli.opening_device.error", error = format!("{e:#}"))
            );
            return Err(e);
        }
    };

    let size_bytes = device.size().unwrap_or(0);
    let size_gb = size_bytes as f64 / 1_000_000_000.0;
    info!(
        "{}",
        t!(
            "legit.cli.detected_capacity",
            size_gb = format!("{size_gb:.2}")
        )
    );

    info!("{}", t!("legit.cli.starting"));
    let pb = ProgressBar::new(config.num_points as u64 * 3);
    pb.set_style(
        ProgressStyle::default_bar()
            .template("[{elapsed_precise}] {bar:40.cyan/blue} {pos:>7}/{len:7} {msg}")
            .unwrap()
            .progress_chars("##-"),
    );
    let report = checker::run_spot_check(&mut device, config.num_points, |ev| match ev {
        checker::CheckEvent::PhaseStarted { phase } => pb.set_message(match phase {
            checker::Phase::Inject => t!("legit.check.phase.inject"),
            checker::Phase::Verify => t!("legit.check.phase.verify"),
            checker::Phase::Restore => t!("legit.check.phase.restore"),
        }),
        _ => pb.inc(1),
    })?;
    pb.finish_with_message(t!("legit.check.finished"));

    println!("{}", t!("legit.cli.report.title"));
    println!(
        "{}",
        t!(
            "legit.cli.report.success",
            successful = report.successful_points,
            total = report.total_points
        )
    );
    println!(
        "{}",
        t!("legit.cli.report.failed", failed = report.failed_points)
    );
    println!(
        "{}",
        t!("legit.cli.report.errors", errors = report.error_points)
    );

    if report.restore_failures > 0 {
        error!(
            "{}",
            t!(
                "legit.cli.alert.restore_failed",
                failed = report.restore_failures
            )
        );
    }
    if report.failed_points > 0 {
        let true_cap_gb = report.true_capacity as f64 / 1_000_000_000.0;
        warn!("{}", t!("legit.cli.alert.fake"));
        warn!(
            "{}",
            t!(
                "legit.cli.alert.true_capacity",
                capacity_gb = format!("{true_cap_gb:.2}")
            )
        );
    } else if report.error_points > 0 {
        warn!("{}", t!("legit.cli.alert.incomplete"));
    } else {
        info!("{}", t!("legit.cli.alert.legit"));
    }

    Ok(())
}
