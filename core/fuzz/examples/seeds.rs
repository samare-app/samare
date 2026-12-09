// SPDX-License-Identifier: GPL-3.0-or-later

//! Writes the seeds of every target into `corpus/<target>/`, then prints one
//! line per target: its name and its `-max_len`. `run.sh` reads that list.

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use samare_fuzz::{TARGETS, seeds};

fn main() -> io::Result<()> {
    let corpus = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus");
    let mut out = io::stdout().lock();
    for target in TARGETS {
        let dir = corpus.join(target.name);
        fs::create_dir_all(&dir)?;
        for (i, seed) in seeds::seeds(target.name).iter().enumerate() {
            fs::write(dir.join(format!("seed-{i:03}")), seed)?;
        }
        writeln!(out, "{} {}", target.name, target.max_len)?;
    }
    Ok(())
}
