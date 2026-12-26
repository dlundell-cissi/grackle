//! Puts the overrides over the generated themes, adds gpui-kit's and the hand-made ones, checks the result, and turns it into static
//! data. The build fails with everything that is wrong.

use std::{env, fmt::Write, fs, path::Path};

fn main() {
    println!("cargo::rerun-if-changed=themes");
    let themes = match showcase_core::files::load(Path::new("themes")) {
        Ok(loaded) => {
            for warning in loaded.warnings {
                println!("cargo::warning={warning}");
            }
            loaded.themes
        }
        Err(problems) => {
            for problem in problems {
                println!("cargo::error={problem}");
            }
            return;
        }
    };
    let mut code = String::from("&[\n");
    for t in &themes {
        writeln!(
            code,
            "Theme {{ name: {:?}, family: {:?}, gpui_kit: {:?}, author: {:?}, url: {:?}, dark: {:?}, json: {:?} }},",
            t.name,
            t.family,
            t.gpui_kit,
            t.author,
            t.url,
            t.dark,
            t.config.to_string(),
        )
        .unwrap();
    }
    code.push(']');
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("themes.rs"), code).unwrap();
}
