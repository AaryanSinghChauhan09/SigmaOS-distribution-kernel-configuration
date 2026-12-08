#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-kconfig — kernel config audit CLI.
//!
//! Usage:
//!   sigmaos-kconfig audit <config-file>
//!   sigmaos-kconfig list <config-file>
//!   sigmaos-kconfig diff <a> <b>
//!   sigmaos-kconfig dir <dir>        # audit all config-* in dir
//!
//! Env SIGMAOS_BOOT_DIR overrides /boot.

use distribution_kernel_configuration as lib;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("usage: sigmaos-kconfig <audit|list|diff|dir> ...");
        return ExitCode::from(2);
    }
    match args[1].as_str() {
        "audit" => match std::fs::read_to_string(&args[2]) {
            Ok(t) => {
                let c = lib::parse_config(&t, &args[2]);
                let missing = lib::audit(&c);
                println!(
                    "{}: {} option(s), {} missing required",
                    args[2],
                    c.values.len(),
                    missing.len()
                );
                for (k, why) in &missing {
                    println!("  MISSING {k} — {why}");
                }
                if missing.is_empty() {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                }
            }
            Err(e) => {
                eprintln!("{}: {e}", args[2]);
                ExitCode::FAILURE
            }
        },
        "list" => match std::fs::read_to_string(&args[2]) {
            Ok(t) => {
                let c = lib::parse_config(&t, &args[2]);
                for (k, v) in &c.values {
                    let vs = match v {
                        lib::ConfigValue::Yes => "y".into(),
                        lib::ConfigValue::Module => "m".into(),
                        lib::ConfigValue::No => "n".into(),
                        lib::ConfigValue::String(s) => format!("\"{s}\""),
                        lib::ConfigValue::Number(n) => n.to_string(),
                    };
                    println!("{k}={vs}");
                }
                println!("{} option(s)", c.values.len());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("{}: {e}", args[2]);
                ExitCode::FAILURE
            }
        },
        "diff" => {
            if args.len() < 4 {
                eprintln!("usage: sigmaos-kconfig diff <a> <b>");
                return ExitCode::from(2);
            }
            let (Ok(ta), Ok(tb)) = (
                std::fs::read_to_string(&args[2]),
                std::fs::read_to_string(&args[3]),
            ) else {
                eprintln!("read failed");
                return ExitCode::FAILURE;
            };
            let a = lib::parse_config(&ta, &args[2]);
            let b = lib::parse_config(&tb, &args[3]);
            let d = lib::diff(&a, &b);
            println!("{} differing option(s)", d.len());
            for (k, va, vb) in d.iter().take(50) {
                println!("  {k}: {:?} → {:?}", va, vb);
            }
            ExitCode::SUCCESS
        }
        "dir" => {
            let dir = std::path::PathBuf::from(args.get(2).cloned().unwrap_or_else(|| {
                std::env::var("SIGMAOS_BOOT_DIR").unwrap_or_else(|_| "/boot".into())
            }));
            let files = lib::find_configs(&dir);
            if files.is_empty() {
                println!("no config files in {}", dir.display());
                return ExitCode::SUCCESS;
            }
            for f in &files {
                let name = f
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .to_string();
                match std::fs::read_to_string(f) {
                    Ok(t) => {
                        let c = lib::parse_config(&t, &name);
                        let missing = lib::audit(&c);
                        println!(
                            "{}: {} opts, {} missing",
                            name,
                            c.values.len(),
                            missing.len()
                        );
                    }
                    Err(e) => println!("{name}: {e}"),
                }
            }
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("usage: sigmaos-kconfig <audit|list|diff|dir> ...");
            ExitCode::from(2)
        }
    }
}
