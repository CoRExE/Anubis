#![allow(dead_code)]

use std::sync::OnceLock;

static LANG: OnceLock<Language> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Language {
    French,
    English,
}

pub fn init() {
    let locale = sys_locale::get_locale().unwrap_or_else(|| "en".to_string());
    let lang = if locale.to_lowercase().starts_with("fr") {
        Language::French
    } else {
        Language::English
    };
    let _ = LANG.set(lang);
}

pub fn get_lang() -> Language {
    *LANG.get().unwrap_or(&Language::English)
}

#[derive(Debug, Clone, Copy)]
pub enum Msg {
    SecurityWarningTitle,
    SecurityWarningLine1,
    SecurityWarningLine2,
    SecurityWarningLine3,
    SecurityWarningLine4,
    SecurityWarningLine5,
    SecurityWarningDivider,
    FinalConfig,
    OpeningDevice,
    StartingSpotCheck,
    ReportTitle,
    AlertFakeDevice,
    AlertIncomplete,
    AlertLegit,
    UiWelcomeTitle,
    UiWelcomeSubtitle,
    UiNoDrivesDetected,
    UiVerifyPrivileges,
    UiManualEntryOption,
    UiSystemDiskRefused,
    UiSelectDevicePrompt,
    UiSelectDeviceHelp,
    UiCancelSelectDevice,
    UiManualEntryPrompt,
    UiCancelManualEntry,
    UiNumPointsPrompt,
    UiInvalidNumPoints,
    UiCancelNumPoints,
    UiNumPointsMinError,
    CheckerZeroCapacity,
    CheckerPhase1,
    CheckerPhase2,
    CheckerPhase3,
    CheckerFinished,
    MacosUnmountWarn,
    MacosUnmountSuccess,
    UnixLockBusy,
    MacosFNoCacheError,
    IoSectorSizeMultipleError,
    LocationUsb,
    LocationRemovable,
    LocationExternal,
    LocationInternal,
    LocationDrive,
    DriveUnknown,
}

impl Msg {
    pub fn get(&self) -> &'static str {
        match get_lang() {
            Language::French => self.to_fr(),
            Language::English => self.to_en(),
        }
    }

    fn to_fr(&self) -> &'static str {
        match self {
            Msg::SecurityWarningTitle => "=== AVERTISSEMENT DE SÉCURITÉ ===",
            Msg::SecurityWarningLine1 => {
                "Ce programme écrit directement sur le périphérique sélectionné."
            }
            Msg::SecurityWarningLine2 => {
                "Bien que les données originales soient sauvegardées et restaurées immédiatement,"
            }
            Msg::SecurityWarningLine3 => {
                "une coupure d'alimentation inopinée pendant le processus PEUT entraîner"
            }
            Msg::SecurityWarningLine4 => "la corruption d'un bloc de données (4Ko).",
            Msg::SecurityWarningLine5 => {
                "Assurez-vous de ne cibler que des disques de test, ou acceptez ce risque minime."
            }
            Msg::SecurityWarningDivider => "=================================\n",
            Msg::FinalConfig => "\nConfiguration finale :",
            Msg::OpeningDevice => "Ouverture du périphérique (désactivation du cache OS)...",
            Msg::StartingSpotCheck => "Début du traitement de Spot-Checking...",
            Msg::ReportTitle => "\n=== RAPPORT D'ANALYSE ===",
            Msg::AlertFakeDevice => {
                "🚨 ALERTE : Ce périphérique ment sur sa capacité ! Il s'agit probablement d'un faux composant (Spoofed Capacity)."
            }
            Msg::AlertIncomplete => {
                "⚠️ L'analyse est incomplète à cause d'erreurs d'entrée/sortie matérielles."
            }
            Msg::AlertLegit => {
                "✅ Le périphérique est LÉGITIME. Toute la capacité annoncée est physiquement présente et fonctionnelle."
            }
            Msg::UiWelcomeTitle => "=== Bienvenue dans DiskLegit ===",
            Msg::UiWelcomeSubtitle => {
                "L'outil de vérification d'intégrité de stockage non destructif.\n"
            }
            Msg::UiNoDrivesDetected => "Aucun disque physique détecté automatiquement.",
            Msg::UiVerifyPrivileges => {
                "Vérifiez que vous avez les droits Administrateur (Windows) ou Root (Linux/macOS)."
            }
            Msg::UiManualEntryOption => "Saisie manuelle personnalisée...",
            Msg::UiSystemDiskRefused => {
                "Ce disque héberge le système ou ce programme : vérification refusée."
            }
            Msg::UiSelectDevicePrompt => "Veuillez sélectionner le périphérique cible :",
            Msg::UiSelectDeviceHelp => {
                "Utilisez les flèches du clavier pour naviguer, et Entrée pour valider."
            }
            Msg::UiCancelSelectDevice => {
                "Annulation ou erreur lors de la sélection du périphérique"
            }
            Msg::UiManualEntryPrompt => {
                "Entrez le chemin complet du périphérique (ex: /dev/sda ou \\\\.\\PhysicalDrive1) :"
            }
            Msg::UiCancelManualEntry => "Annulation de la saisie manuelle",
            Msg::UiNumPointsPrompt => "Nombre de points de vérification ?",
            Msg::UiInvalidNumPoints => "Veuillez entrer un entier positif valide.",
            Msg::UiCancelNumPoints => "Annulation ou erreur lors de la saisie du nombre de points",
            Msg::UiNumPointsMinError => "Le nombre de points doit être supérieur à 0.",
            Msg::CheckerZeroCapacity => "La capacité du disque lue est de 0 octet.",
            Msg::CheckerPhase1 => "Phase 1/3 : Sauvegarde et injection...",
            Msg::CheckerPhase2 => "Phase 2/3 : Vérification de la capacité...",
            Msg::CheckerPhase3 => "Phase 3/3 : Restauration des données (CRITIQUE)...",
            Msg::CheckerFinished => "Analyse terminée !",
            Msg::MacosUnmountWarn => {
                "Le périphérique est monté par macOS (Resource busy). Tentative de démontage automatique..."
            }
            Msg::MacosUnmountSuccess => "Démontage réussi. Réouverture...",
            Msg::UnixLockBusy => {
                "Le périphérique est verrouillé par l'OS (Resource busy). Démontez-le d'abord."
            }
            Msg::MacosFNoCacheError => "Impossible d'activer F_NOCACHE sur macOS",
            Msg::IoSectorSizeMultipleError => {
                "La taille du buffer n'est pas un multiple de la taille du secteur."
            }
            Msg::LocationUsb => "[USB/Amovible]",
            Msg::LocationRemovable => "[Amovible/USB]",
            Msg::LocationExternal => "[Externe/USB]",
            Msg::LocationInternal => "[Interne]",
            Msg::LocationDrive => "[Lecteur]",
            Msg::DriveUnknown => "Disque Inconnu",
        }
    }

    fn to_en(&self) -> &'static str {
        match self {
            Msg::SecurityWarningTitle => "=== SECURITY WARNING ===",
            Msg::SecurityWarningLine1 => "This program writes directly to the selected device.",
            Msg::SecurityWarningLine2 => {
                "Although the original data is backed up and restored immediately,"
            }
            Msg::SecurityWarningLine3 => "an unexpected power cut during the process CAN lead to",
            Msg::SecurityWarningLine4 => "the corruption of a data block (4KB).",
            Msg::SecurityWarningLine5 => {
                "Make sure to target test disks only, or accept this minimal risk."
            }
            Msg::SecurityWarningDivider => "=================================\n",
            Msg::FinalConfig => "\nFinal configuration:",
            Msg::OpeningDevice => "Opening device (disabling OS cache)...",
            Msg::StartingSpotCheck => "Starting Spot-Checking process...",
            Msg::ReportTitle => "\n=== ANALYSIS REPORT ===",
            Msg::AlertFakeDevice => {
                "🚨 WARNING: This device is lying about its capacity! It is likely a fake storage drive (Spoofed Capacity)."
            }
            Msg::AlertIncomplete => {
                "⚠️ The analysis is incomplete due to hardware input/output errors."
            }
            Msg::AlertLegit => {
                "✅ The device is LEGITIMATE. All declared capacity is physically present and functional."
            }
            Msg::UiWelcomeTitle => "=== Welcome to DiskLegit ===",
            Msg::UiWelcomeSubtitle => "The non-destructive storage integrity verification tool.\n",
            Msg::UiNoDrivesDetected => "No physical drives automatically detected.",
            Msg::UiVerifyPrivileges => {
                "Please verify that you have Administrator (Windows) or Root (Linux/macOS) privileges."
            }
            Msg::UiManualEntryOption => "Custom manual entry...",
            Msg::UiSystemDiskRefused => "This disk hosts the OS or this program: check refused.",
            Msg::UiSelectDevicePrompt => "Please select the target device:",
            Msg::UiSelectDeviceHelp => "Use the arrow keys to navigate, and Enter to validate.",
            Msg::UiCancelSelectDevice => "Cancellation or error during device selection",
            Msg::UiManualEntryPrompt => {
                "Enter the full path of the device (e.g., /dev/sda or \\\\.\\PhysicalDrive1):"
            }
            Msg::UiCancelManualEntry => "Cancellation of manual entry",
            Msg::UiNumPointsPrompt => "Number of verification points?",
            Msg::UiInvalidNumPoints => "Please enter a valid positive integer.",
            Msg::UiCancelNumPoints => "Cancellation or error during verification points entry",
            Msg::UiNumPointsMinError => "The number of verification points must be greater than 0.",
            Msg::CheckerZeroCapacity => "The read disk capacity is 0 bytes.",
            Msg::CheckerPhase1 => "Phase 1/3: Backup and injection...",
            Msg::CheckerPhase2 => "Phase 2/3: Capacity verification...",
            Msg::CheckerPhase3 => "Phase 3/3: Restoring data (CRITICAL)...",
            Msg::CheckerFinished => "Analysis complete!",
            Msg::MacosUnmountWarn => {
                "Device is mounted by macOS (Resource busy). Attempting automatic unmount..."
            }
            Msg::MacosUnmountSuccess => "Unmount successful. Reopening...",
            Msg::UnixLockBusy => "Device is locked by the OS (Resource busy). Dismount it first.",
            Msg::MacosFNoCacheError => "Unable to enable F_NOCACHE on macOS",
            Msg::IoSectorSizeMultipleError => {
                "The buffer size is not a multiple of the sector size."
            }
            Msg::LocationUsb => "[USB/Removable]",
            Msg::LocationRemovable => "[Removable/USB]",
            Msg::LocationExternal => "[External/USB]",
            Msg::LocationInternal => "[Internal]",
            Msg::LocationDrive => "[Drive]",
            Msg::DriveUnknown => "Unknown Drive",
        }
    }
}

pub fn final_config_device(device: &str) -> String {
    match get_lang() {
        Language::French => format!("- Périphérique : {}", device),
        Language::English => format!("- Device: {}", device),
    }
}

pub fn final_config_points(points: u32) -> String {
    match get_lang() {
        Language::French => format!("- Points à vérifier : {}", points),
        Language::English => format!("- Verification points: {}", points),
    }
}

pub fn error_opening_device(err: &anyhow::Error) -> String {
    match get_lang() {
        Language::French => format!("Erreur lors de l'ouverture du périphérique : {:#}", err),
        Language::English => format!("Error opening device: {:#}", err),
    }
}

pub fn detected_capacity(size_gb: f64) -> String {
    match get_lang() {
        Language::French => format!("Capacité détectée : {:.2} Go", size_gb),
        Language::English => format!("Detected capacity: {:.2} GB", size_gb),
    }
}

pub fn report_success(successful: u32, total: u32) -> String {
    match get_lang() {
        Language::French => format!("Points vérifiés avec succès : {} / {}", successful, total),
        Language::English => format!("Points verified successfully: {} / {}", successful, total),
    }
}

pub fn report_failed(failed: u32) -> String {
    match get_lang() {
        Language::French => format!("Points falsifiés (Spoofing) : {}", failed),
        Language::English => format!("Spoofed points (capacity spoofing): {}", failed),
    }
}

pub fn report_error(errors: u32) -> String {
    match get_lang() {
        Language::French => format!("Erreurs de lecture/écriture : {}", errors),
        Language::English => format!("Read/write errors: {}", errors),
    }
}

pub fn alert_true_capacity(capacity_gb: f64) -> String {
    match get_lang() {
        Language::French => format!("💥 CAPACITÉ RÉELLE ESTIMÉE : {:.2} Go", capacity_gb),
        Language::English => format!("💥 ESTIMATED TRUE CAPACITY: {:.2} GB", capacity_gb),
    }
}

pub fn ui_num_points_help(size_gb: f64, recommended: u32) -> String {
    match get_lang() {
        Language::French => format!(
            "Valeur recommandée pour ce disque ({:.1} Go) : {}",
            size_gb, recommended
        ),
        Language::English => format!(
            "Recommended value for this drive ({:.1} GB): {}",
            size_gb, recommended
        ),
    }
}

pub fn checker_restore_failed(offset: u64) -> String {
    match get_lang() {
        Language::French => format!(
            "ALERTE: Impossible de restaurer le bloc à l'offset {}.",
            offset
        ),
        Language::English => format!("WARNING: Failed to restore block at offset {}.", offset),
    }
}

pub fn macos_unmount_error_open(path: &str) -> String {
    match get_lang() {
        Language::French => format!("Impossible d'ouvrir {} même après démontage.", path),
        Language::English => format!("Unable to open {} even after unmounting.", path),
    }
}

pub fn macos_unmount_error_dismount(base_path: &str) -> String {
    match get_lang() {
        Language::French => format!(
            "Impossible de démonter {}. Démontez-le manuellement avec l'Utilitaire de Disque.",
            base_path
        ),
        Language::English => format!(
            "Unable to unmount {}. Please unmount it manually using Disk Utility.",
            base_path
        ),
    }
}

pub fn unix_open_error_sudo(path: &str) -> String {
    match get_lang() {
        Language::French => format!(
            "Impossible d'ouvrir le périphérique {}. Vérifiez vos privilèges (sudo).",
            path
        ),
        Language::English => format!(
            "Unable to open device {}. Please check your privileges (sudo).",
            path
        ),
    }
}

pub fn windows_open_error_admin(path: &str) -> String {
    match get_lang() {
        Language::French => format!(
            "Impossible d'ouvrir le périphérique {}. Vérifiez vos privilèges (Administrateur).",
            path
        ),
        Language::English => format!(
            "Unable to open device {}. Please check your privileges (Administrator).",
            path
        ),
    }
}

pub fn windows_ioctl_length_error(err: &std::io::Error) -> String {
    match get_lang() {
        Language::French => format!(
            "Échec de DeviceIoControl (IOCTL_DISK_GET_LENGTH_INFO): {}",
            err
        ),
        Language::English => format!(
            "DeviceIoControl failed (IOCTL_DISK_GET_LENGTH_INFO): {}",
            err
        ),
    }
}

pub fn drive_display_name(location: &str, name: &str, size_gb: f64, path: &str) -> String {
    match get_lang() {
        Language::French => format!("{} {} ({:.1} Go) - {}", location, name, size_gb, path),
        Language::English => format!("{} {} ({:.1} GB) - {}", location, name, size_gb, path),
    }
}

pub fn drive_display_name_lecteur(
    location: &str,
    device_id: &str,
    size_gb: f64,
    path: &str,
) -> String {
    match get_lang() {
        Language::French => format!(
            "{} Lecteur {} ({:.1} Go) - {}",
            location, device_id, size_gb, path
        ),
        Language::English => format!(
            "{} Drive {} ({:.1} GB) - {}",
            location, device_id, size_gb, path
        ),
    }
}

pub fn drive_display_name_lecteur_volume(
    location: &str,
    device_id: &str,
    volume_name: &str,
    size_gb: f64,
    path: &str,
) -> String {
    match get_lang() {
        Language::French => format!(
            "{} Lecteur {} '{}' ({:.1} Go) - {}",
            location, device_id, volume_name, size_gb, path
        ),
        Language::English => format!(
            "{} Drive {} '{}' ({:.1} GB) - {}",
            location, device_id, volume_name, size_gb, path
        ),
    }
}

pub fn drive_display_name_simple(letter: char, path: &str) -> String {
    match get_lang() {
        Language::French => format!("[Lecteur] {}: - {}", letter, path),
        Language::English => format!("[Drive] {}: - {}", letter, path),
    }
}
