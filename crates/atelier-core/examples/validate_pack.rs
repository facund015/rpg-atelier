use atelier_core::compendium::load_packs_from_path;
use std::env;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    if args.is_empty() {
        eprintln!("Usage: validate_pack <dir-or-zip> [...]");
        return ExitCode::from(2);
    }

    let mut failed = false;
    for target in args {
        match load_packs_from_path(&target) {
            Ok(packs) => {
                let total_entries: usize = packs.iter().map(|p| p.entries.len()).sum();
                println!(
                    "OK {target}: {} pack(s), {total_entries} entry/entries",
                    packs.len()
                );
                for pack in packs {
                    println!(
                        "  - {} ({}, edition={}) [{} entries]",
                        pack.manifest.id,
                        pack.manifest.system_id,
                        pack.manifest.edition.as_deref().unwrap_or("any"),
                        pack.entries.len()
                    );
                }
            }
            Err(err) => {
                eprintln!("ERR {target}: {err}");
                failed = true;
            }
        }
    }

    if failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}
