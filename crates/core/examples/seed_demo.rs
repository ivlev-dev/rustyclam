use chrono::Utc;
use rustyclam_core::{AppPaths, Detection, HistoryStore, Quarantine, ScanReport, ScanStatus};
use std::path::PathBuf;

fn main() {
    let paths = AppPaths::discover().expect("app paths");
    paths.ensure_dirs().expect("create directories");
    let quarantine = Quarantine::new(paths.quarantine_dir());
    let scratch = std::env::temp_dir().join(format!("rustyclam-seed-{}", std::process::id()));
    std::fs::create_dir_all(&scratch).expect("scratch dir");

    let first = scratch.join("invoice_2026_12.com");
    std::fs::write(
        &first,
        b"X5O!P%@AP[4\\PZX54(P^)7CC)7}$EICAR-STANDARD-ANTIVIRUS-TEST-FILE!$H+H*",
    )
    .expect("write eicar");
    if let Ok(entry) = quarantine.add(&first, "Eicar-Test-Signature") {
        println!(
            "quarantined: {} ({} bytes)",
            entry.file_name, entry.size_bytes
        );
    }

    let second = scratch.join("cracked_tool_setup.exe");
    std::fs::write(&second, b"demo payload for quarantine screen").expect("write demo");
    if let Ok(entry) = quarantine.add(&second, "Win.Trojan.Demo-1") {
        println!(
            "quarantined: {} ({} bytes)",
            entry.file_name, entry.size_bytes
        );
    }

    let history = HistoryStore::new(paths.history_file());
    let now = Utc::now();
    let reports = vec![
        ScanReport {
            id: "demo-clean-scan".to_string(),
            started_at: now - chrono::Duration::hours(26),
            finished_at: now - chrono::Duration::hours(26) + chrono::Duration::seconds(74),
            duration_ms: 74_300,
            targets: vec![
                PathBuf::from("/home/user/Downloads"),
                PathBuf::from("/home/user/Documents"),
            ],
            files_scanned: 1284,
            bytes_scanned: 734_003_200,
            detections: Vec::new(),
            errors: 2,
            status: ScanStatus::Clean,
            engine_version: "1.5.5".to_string(),
            database_version: "28215 (18.12.2026)".to_string(),
            signatures: 362_128,
        },
        ScanReport {
            id: "demo-threat-scan".to_string(),
            started_at: now - chrono::Duration::minutes(12),
            finished_at: now - chrono::Duration::minutes(12) + chrono::Duration::seconds(31),
            duration_ms: 31_800,
            targets: vec![PathBuf::from("/home/user/Downloads")],
            files_scanned: 37,
            bytes_scanned: 12_582_912,
            detections: vec![Detection {
                path: PathBuf::from("/home/user/Downloads/invoice_2026_12.com"),
                signature: "Eicar-Test-Signature".to_string(),
            }],
            errors: 0,
            status: ScanStatus::ThreatsFound,
            engine_version: "1.5.5".to_string(),
            database_version: "28215 (18.12.2026)".to_string(),
            signatures: 362_128,
        },
        ScanReport {
            id: "demo-cancelled-scan".to_string(),
            started_at: now - chrono::Duration::days(3),
            finished_at: now - chrono::Duration::days(3) + chrono::Duration::seconds(9),
            duration_ms: 9_100,
            targets: vec![PathBuf::from("/home/user")],
            files_scanned: 412,
            bytes_scanned: 94_371_840,
            detections: Vec::new(),
            errors: 0,
            status: ScanStatus::Cancelled,
            engine_version: "1.5.5".to_string(),
            database_version: "28215 (18.12.2026)".to_string(),
            signatures: 362_128,
        },
    ];
    for report in &reports {
        history.append(report).expect("append history");
    }
    println!(
        "seeded: {} quarantine entries, {} history records",
        quarantine.list().map(|items| items.len()).unwrap_or(0),
        reports.len()
    );
    let _ = std::fs::remove_dir_all(&scratch);
}
