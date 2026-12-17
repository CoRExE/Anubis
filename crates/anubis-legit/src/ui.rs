use anubis_legit::drives::{self, DriveInfo};
use anubis_legit::i18n::{self, Msg};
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
    println!("{}", Msg::UiWelcomeTitle.get());
    println!("{}", Msg::UiWelcomeSubtitle.get());

    let mut drives_list = drives::list_physical_drives();
    if drives_list.is_empty() {
        tracing::warn!("{}", Msg::UiNoDrivesDetected.get());
        tracing::warn!("{}", Msg::UiVerifyPrivileges.get());
    }

    // Add manual custom input option at the end
    drives_list.push(DriveInfo {
        display_name: Msg::UiManualEntryOption.get().to_string(),
        path: "manuel".to_string(),
        size_bytes: 0,
        model: String::new(),
        removable: false,
        system: false,
    });

    let selected_drive = Select::new(Msg::UiSelectDevicePrompt.get(), drives_list)
        .with_help_message(Msg::UiSelectDeviceHelp.get())
        .prompt()
        .context(Msg::UiCancelSelectDevice.get())?;

    if selected_drive.system {
        anyhow::bail!("{}", Msg::UiSystemDiskRefused.get());
    }

    let mut device_path = selected_drive.path.clone();
    let size_bytes = selected_drive.size_bytes;

    if device_path == "manuel" {
        device_path = Text::new(Msg::UiManualEntryPrompt.get())
            .prompt()
            .context(Msg::UiCancelManualEntry.get())?;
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

    let num_points = CustomType::<u32>::new(Msg::UiNumPointsPrompt.get())
        .with_default(recommended_points)
        .with_error_message(Msg::UiInvalidNumPoints.get())
        .with_help_message(&i18n::ui_num_points_help(size_gb, recommended_points))
        .prompt()
        .context(Msg::UiCancelNumPoints.get())?;

    if num_points == 0 {
        anyhow::bail!("{}", Msg::UiNumPointsMinError.get());
    }

    Ok(AppConfig {
        target_device: device_path,
        num_points,
    })
}
