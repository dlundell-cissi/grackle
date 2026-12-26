//! `cargo xtask themes`: makes showcase's themes from Gogh's. See themes/README.md.

mod generate;
mod gogh;

use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let done = match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["themes"] => themes(),
        _ => Err("usage: cargo xtask themes".into()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("xtask: {e}");
            ExitCode::FAILURE
        }
    }
}

fn themes() -> Result<(), String> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../themes");
    gogh::update(&dir)?;
    let files = generate::all(&dir)?;
    generate::write(&dir, &files)?;
    println!("{} themes in generated/", files.themes.len());
    // the build of showcase says the same, but this shows it at once
    let loaded = showcase_core::files::load(&dir).map_err(|problems| problems.join("\n       "))?;
    for warning in loaded.warnings {
        eprintln!("warning: {warning}");
    }
    Ok(())
}
