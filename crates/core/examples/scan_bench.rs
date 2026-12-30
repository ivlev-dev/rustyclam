use rustyclam_core::{
    ClamEngine, ScanConfig, default_database_path, scan_with_engine, scan_with_engine_parallel,
};
use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let target = args
        .get(1)
        .cloned()
        .unwrap_or_else(|| String::from("/usr/bin"));
    let workers: usize = args
        .get(2)
        .and_then(|value| value.parse().ok())
        .unwrap_or(4);
    let database = default_database_path();
    let config = ScanConfig::default();
    let started = Instant::now();
    let engine = ClamEngine::load(&database, &config).expect("engine load");
    println!("engine load: {} ms", started.elapsed().as_millis());
    let cancel = AtomicBool::new(false);
    let targets = vec![PathBuf::from(&target)];
    let started = Instant::now();
    let report = if workers <= 1 {
        scan_with_engine(&engine, &targets, &config, &cancel, &mut |_| {})
    } else {
        scan_with_engine_parallel(&engine, &targets, &config, &cancel, workers, &mut |_| {})
    };
    println!(
        "workers={} target={} files={} duration={} ms wall={} ms status={:?}",
        workers,
        target,
        report.files_scanned,
        report.duration_ms,
        started.elapsed().as_millis(),
        report.status
    );
}
