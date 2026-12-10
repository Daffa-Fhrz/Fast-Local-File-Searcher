//! Integration benchmark for the search engine.
//!
//! Run with: cargo test --release --test benchmark -- --ignored --nocapture
//!
//! Required environment variables:
//! - BENCH_DIR: Path to the directory to index and search
//! - BENCH_QUERIES: (optional) Comma-separated search queries, default: "rust,data,sistem,file,test"

use std::env;
use std::fs;
use std::path::Path;
use std::time::Instant;

use fast_file_searcher::core::{IndexStats, SearchEngine};

/// Calculate total size of all files in a directory (in MB).
fn dir_size_mb(dir: &Path) -> f64 {
    fn size_of_dir(path: &Path) -> u64 {
        fs::read_dir(path)
            .map(|entries| {
                entries
                    .filter_map(|entry| entry.ok())
                    .map(|entry| {
                        let path = entry.path();
                        if path.is_dir() {
                            size_of_dir(&path)
                        } else {
                            entry.metadata().map(|m| m.len()).unwrap_or(0)
                        }
                    })
                    .sum()
            })
            .unwrap_or(0)
    }

    size_of_dir(dir) as f64 / 1_048_576.0
}

/// Recursively remove a directory if it exists.
fn remove_dir_if_exists(path: &Path) {
    if path.exists() {
        let _ = fs::remove_dir_all(path);
    }
}

#[test]
#[ignore]
fn benchmark_index_and_search() {
    // Read BENCH_DIR from environment
    let bench_dir = env::var("BENCH_DIR").expect(
        "BENCH_DIR environment variable not set. \
         Please set it to the directory you want to benchmark (e.g., BENCH_DIR=/path/to/files).",
    );
    let bench_dir_path = Path::new(&bench_dir);
    assert!(
        bench_dir_path.is_dir(),
        "BENCH_DIR '{}' is not a valid directory",
        bench_dir_path.display()
    );

    // Calculate total size of the benchmark directory
    let total_size_mb = dir_size_mb(bench_dir_path);
    println!("\n=== Benchmark Configuration ===");
    println!("Benchmark directory: {}", bench_dir_path.display());
    println!("Total directory size: {:.2} MB", total_size_mb);

    // Read BENCH_QUERIES from environment or use default
    let queries_str = env::var("BENCH_QUERIES").unwrap_or_else(|_| {
        "rust,data,sistem,file,test".to_string()
    });
    let queries: Vec<String> = queries_str
        .split(',')
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect();
    println!("Search queries: {:?}", queries);
    println!("================================\n");

    // Create a unique temporary index directory
    let temp_index_dir = env::temp_dir().join(format!(
        "fast-file-searcher-bench-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));

    // Ensure clean start
    remove_dir_if_exists(&temp_index_dir);
    fs::create_dir_all(&temp_index_dir).expect("create temp index dir");

    // Create the search engine
    let engine = SearchEngine::open_or_create(&temp_index_dir).expect("create search engine");

    // ============ INDEXING BENCHMARK ============
    println!("=== Indexing Benchmark (3 runs) ===");
    let mut indexing_times = Vec::new();
    let mut final_stats: Option<IndexStats> = None;

    for run in 1..=3 {
        let start = Instant::now();
        let stats = engine
            .index_directory(bench_dir_path)
            .expect("index directory should succeed");
        let elapsed_ms = start.elapsed().as_millis() as u64;

        indexing_times.push(elapsed_ms);
        final_stats = Some(stats.clone());

        println!(
            "Run {}: {} ms (total_files={}, indexed_files={}, skipped_files={})",
            run, elapsed_ms, stats.total_files, stats.indexed_files, stats.skipped_files
        );
    }

    let cold_run_ms = indexing_times[0];
    let avg_indexing_ms: u64 = (indexing_times.iter().sum::<u64>() as f64 / indexing_times.len() as f64) as u64;

    let stats = final_stats.expect("should have stats from last run");
    println!("\n--- Indexing Summary ---");
    println!("Cold run (1st):     {} ms", cold_run_ms);
    println!("Average (3 runs):   {} ms", avg_indexing_ms);
    println!("Total files found:  {}", stats.total_files);
    println!("Indexed files:      {}", stats.indexed_files);
    println!("Skipped files:      {}", stats.skipped_files);
    println!("Directory size:     {:.2} MB", total_size_mb);
    if stats.indexed_files > 0 {
        println!("Indexing throughput: {:.2} files/s", stats.indexed_files as f64 / (avg_indexing_ms as f64 / 1000.0));
        println!("Indexing throughput: {:.2} MB/s", total_size_mb / (avg_indexing_ms as f64 / 1000.0));
    }
    println!("--------------------------\n");

    // ============ SEARCH BENCHMARK ============
    println!("=== Search Benchmark (10 runs per query) ===");
    for query in &queries {
        let mut search_times = Vec::new();

        // Warm-up run (not counted)
        let _ = engine.search(query, None, 50).expect("warm-up search");

        for _ in 0..10 {
            let start = Instant::now();
            let _ = engine.search(query, None, 50).expect("search should succeed");
            search_times.push(start.elapsed().as_micros() as f64);
        }

        let avg_us: f64 = search_times.iter().sum::<f64>() / search_times.len() as f64;
        let avg_ms = avg_us / 1000.0;

        println!("Query '{}': {:.3} ms avg", query, avg_ms);
    }
    println!("============================================\n");

    // Cleanup
    remove_dir_if_exists(&temp_index_dir);
    println!("Cleaned up temporary index directory: {}", temp_index_dir.display());
}