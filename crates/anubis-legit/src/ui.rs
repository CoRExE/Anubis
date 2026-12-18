use anubis_disk::Disk;
use anubis_i18n::t;
use anyhow::{Context, Result};
use inquire::{CustomType, Select, Text};

/// The device to check: one from the list, or a path typed by hand.
#[derive(Debug, Clone)]
pub enum Target {
    Disk(Disk),
    Path(String),
}

impl Target {
    pub fn path(&self) -> &str {
        match self {
            Target::Disk(d) => &d.path,
            Target::Path(p) => p,
        }
    }
}

/// Application configuration generated from the user interface
#[derive(Debug, Clone)]
pub struct AppConfig {
    pub target: Target,
    pub num_points: u32,
}

/// One line of the device menu.
struct Choice {
    label: String,
    disk: Option<Disk>,
}

impl std::fmt::Display for Choice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

fn label(d: &Disk) -> String {
    let location = if d.removable {
        t!("legit.drives.location.removable")
    } else {
        t!("legit.drives.location.internal")
    };
    let name = if d.model.is_empty() {
        t!("legit.drives.unknown").to_string()
    } else {
        d.model.clone()
    };
    t!(
        "legit.drives.name",
        location = location,
        name = name,
        size_gb = format!("{:.1}", d.size_bytes as f64 / 1_000_000_000.0),
        path = d.path
    )
}

/// Launches the interactive menu to configure the application
pub fn run_interactive_menu() -> Result<AppConfig> {
    println!("{}", t!("legit.cli.welcome.title"));
    println!("{}", t!("legit.cli.welcome.subtitle"));

    let disks = anubis_disk::list_disks();
    if disks.is_empty() {
        tracing::warn!("{}", t!("legit.cli.no_drives"));
        tracing::warn!("{}", t!("legit.cli.check_privileges"));
    }

    let mut choices: Vec<Choice> = disks
        .into_iter()
        .map(|d| Choice {
            label: label(&d),
            disk: Some(d),
        })
        .collect();
    choices.push(Choice {
        label: t!("legit.cli.manual_entry.option").to_string(),
        disk: None,
    });

    let selected = Select::new(t!("legit.cli.select_device.prompt"), choices)
        .with_help_message(t!("legit.cli.select_device.help"))
        .prompt()
        .context(t!("legit.cli.select_device.cancel"))?;

    let (target, size_bytes) = match selected.disk {
        Some(d) if d.system => anyhow::bail!("{}", t!("legit.cli.system_disk_refused")),
        Some(d) => {
            let size = d.size_bytes;
            (Target::Disk(d), size)
        }
        None => {
            let path = Text::new(t!("legit.cli.manual_entry.prompt"))
                .prompt()
                .context(t!("legit.cli.manual_entry.cancel"))?;
            (Target::Path(path), 0)
        }
    };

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

    Ok(AppConfig { target, num_points })
}
