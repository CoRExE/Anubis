use anubis_i18n::t;
use anubis_legit::drives::{self, DriveInfo};
use anyhow::{Context, Result};
use inquire::{CustomType, Select, Text};

/// Application configuration generated from the user interface
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub target_device: String,
    pub num_points: u32,
}

/// Launches the interactive menu to configure the application
pub fn run_interactive_menu() -> Result<AppConfig> {
    println!("{}", t!("legit.cli.welcome.title"));
    println!("{}", t!("legit.cli.welcome.subtitle"));

    let mut drives_list = drives::list_physical_drives();
    if drives_list.is_empty() {
        tracing::warn!("{}", t!("legit.cli.no_drives"));
        tracing::warn!("{}", t!("legit.cli.check_privileges"));
    }

    // Add manual custom input option at the end
    drives_list.push(DriveInfo {
        display_name: t!("legit.cli.manual_entry.option").to_string(),
        path: "manuel".to_string(),
        size_bytes: 0,
        model: String::new(),
        removable: false,
        system: false,
    });

    let selected_drive = Select::new(t!("legit.cli.select_device.prompt"), drives_list)
        .with_help_message(t!("legit.cli.select_device.help"))
        .prompt()
        .context(t!("legit.cli.select_device.cancel"))?;

    if selected_drive.system {
        anyhow::bail!("{}", t!("legit.cli.system_disk_refused"));
    }

    let mut device_path = selected_drive.path.clone();
    let size_bytes = selected_drive.size_bytes;

    if device_path == "manuel" {
        device_path = Text::new(t!("legit.cli.manual_entry.prompt"))
            .prompt()
            .context(t!("legit.cli.manual_entry.cancel"))?;
    }

    // Recommended points calculation:
    // Target approximately 4 verification points per GB (roughly 250 MB apart),
    // with a minimum default of 576 points.
    let size_gb = (size_bytes as f64) / 1_000_000_000.0;
    let computed_points = (size_gb * 4.0) as u32;
    let recommended_points = if computed_points < 576 {
        576
    } else {
        computed_points
    };

    let num_points = CustomType::<u32>::new(t!("legit.cli.points.prompt"))
        .with_default(recommended_points)
        .with_error_message(t!("legit.cli.points.invalid"))
        .with_help_message(&t!(
            "legit.cli.points.help",
            size_gb = format!("{size_gb:.1}"),
            recommended = recommended_points
        ))
        .prompt()
        .context(t!("legit.cli.points.cancel"))?;

    if num_points == 0 {
        anyhow::bail!("{}", t!("legit.check.points_min"));
    }

    Ok(AppConfig {
        target_device: device_path,
        num_points,
    })
}
