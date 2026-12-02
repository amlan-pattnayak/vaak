use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::Result;
use vaak_core::config::{load_modes, DictionaryConfig, VaakConfig};

fn config_root() -> PathBuf {
    if let Ok(appdata) = env::var("APPDATA") {
        return PathBuf::from(appdata).join("vaak");
    }
    if let Ok(home) = env::var("HOME") {
        return PathBuf::from(home).join(".config").join("vaak");
    }
    PathBuf::from(".vaak")
}

fn check_gpu() -> String {
    match Command::new("nvidia-smi")
        .args(["--query-gpu=name,memory.total,memory.free", "--format=csv,noheader"])
        .output()
    {
        Ok(out) if out.status.success() => {
            format!("PASS  {}", String::from_utf8_lossy(&out.stdout).trim())
        }
        _ => "WARN  nvidia-smi not found (CPU or BYOK fallback required)".to_string(),
    }
}

fn run_doctor(root: &Path) -> Result<()> {
    println!("vaak doctor — config root: {}\n", root.display());
    println!("[GPU]    {}", check_gpu());

    let cfg_path = root.join("config.toml");
    match VaakConfig::load(&cfg_path) {
        Ok(cfg) => {
            println!("[Config] PASS  loaded {}", cfg_path.display());
            let stt_ok = root.join(&cfg.stt.local_model).exists();
            let llm_ok = root.join(&cfg.llm.local_model).exists();
            println!(
                "[Models] {}  whisper={} | llm={}",
                if stt_ok && llm_ok { "PASS" } else { "WARN" },
                if stt_ok { "present" } else { "missing (run scripts/fetch-models.ps1)" },
                if llm_ok { "present" } else { "missing (run scripts/fetch-models.ps1)" },
            );
            println!(
                "[BYOK]   INFO  groq.enabled={} (local-only default)",
                cfg.byok.groq.enabled
            );
        }
        Err(e) => {
            println!("[Config] FAIL  {e}");
        }
    }

    let dict_path = root.join("dictionary.toml");
    match DictionaryConfig::load(&dict_path) {
        Ok(d) => println!(
            "[Dict]   PASS  {} prime terms, {} phonetic rules",
            d.whisper_prime.terms.len(),
            d.phonetic_map.len()
        ),
        Err(e) => println!("[Dict]   WARN  {e}"),
    }

    let modes_dir = root.join("modes");
    match load_modes(&modes_dir) {
        Ok(modes) => {
            let names: Vec<String> = modes.iter().map(|m| m.id.clone()).collect();
            println!("[Modes]  PASS  {} loaded ({})", modes.len(), names.join(", "));
        }
        Err(e) => println!("[Modes]  WARN  {e}"),
    }

    Ok(())
}

fn main() -> Result<()> {
    let args: Vec<String> = env::args().skip(1).collect();
    let root = config_root();

    match args.first().map(String::as_str) {
        Some("doctor") => run_doctor(&root)?,
        _ => {
            println!("vaak 0.1.0 — developer-first voice dictation for Windows + WSL2");
            println!("\nUsage:");
            println!("  vaak doctor    Check GPU, models, config, and mode profiles");
        }
    }
    Ok(())
}
