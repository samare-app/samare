// SPDX-License-Identifier: GPL-3.0-or-later

//! Replays the seeds and the regressions of every target on the stable
//! toolchain, without libFuzzer: `cargo test --no-default-features`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use samare_fuzz::{TARGETS, seeds};

fn fuzz_dir() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

/// Files directly in `dir`, sorted. Empty when the directory does not exist.
fn files(dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .map(|entry| entry.expect("directory entry").path())
        .collect();
    files.sort();
    files
}

#[test]
fn seeds_pass() {
    for target in TARGETS {
        let seeds = seeds::seeds(target.name);
        assert!(!seeds.is_empty(), "no seed for {}", target.name);
        for seed in seeds {
            assert!(
                seed.len() <= target.max_len,
                "seed longer than -max_len for {}",
                target.name
            );
            (target.check)(&seed);
        }
    }
}

/// Every input that once crashed a target, in `regressions/<target>/`.
#[test]
fn regressions_pass() {
    for target in TARGETS {
        for file in files(&fuzz_dir().join("regressions").join(target.name)) {
            let input = fs::read(&file).expect("regression input");
            assert!(
                input.len() <= target.max_len,
                "{} is longer than -max_len",
                file.display()
            );
            (target.check)(&input);
        }
    }
}

/// `TARGETS`, `fuzz_targets/` and `regressions/` name the same targets.
#[test]
fn targets_match() {
    let names: BTreeSet<String> = TARGETS.iter().map(|t| t.name.to_owned()).collect();
    let stem = |path: &PathBuf| {
        path.file_stem()
            .and_then(|stem| stem.to_str())
            .expect("file name")
            .to_owned()
    };

    let binaries: BTreeSet<String> = files(&fuzz_dir().join("fuzz_targets"))
        .iter()
        .map(stem)
        .collect();
    assert_eq!(binaries, names, "fuzz_targets/ and TARGETS differ");

    for dir in files(&fuzz_dir().join("regressions")) {
        assert!(
            names.contains(&stem(&dir)),
            "regressions/{} is not a target",
            stem(&dir)
        );
    }
}
