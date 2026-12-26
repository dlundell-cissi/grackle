//! Turns the files in themes/ into static data, so that a program with plumage in it reads none of them.

use std::{env, fmt::Write, fs, path::Path};

#[allow(dead_code)]
#[path = "src/color.rs"]
mod color;
#[path = "src/gogh.rs"]
mod gogh;

fn main() {
    println!("cargo::rerun-if-changed=themes");
    println!("cargo::rerun-if-changed=src/color.rs");
    println!("cargo::rerun-if-changed=src/gogh.rs");
    let mut themes = Vec::new();
    for entry in fs::read_dir("themes").unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "yml") {
            let text = fs::read_to_string(&path).unwrap();
            themes.push(gogh::parse(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display())));
        }
    }
    themes.sort_by_key(|t| t.name.to_lowercase());
    if let Some(pair) = themes.windows(2).find(|w| w[0].name.to_lowercase() == w[1].name.to_lowercase()) {
        panic!("two themes are called {}", pair[0].name);
    }

    let mut code = String::from("&[\n");
    for t in &themes {
        let ansi = t.palette.ansi.map(code_of).join(", ");
        let [background, foreground, cursor] = [t.palette.background, t.palette.foreground, t.palette.cursor].map(code_of);
        writeln!(
            code,
            "Theme {{ name: Cow::Borrowed({:?}), author: Cow::Borrowed({:?}), palette: TerminalPalette {{ ansi: [{ansi}], background: {background}, foreground: {foreground}, cursor: {cursor} }} }},",
            t.name, t.author,
        )
        .unwrap();
    }
    code.push(']');
    fs::write(Path::new(&env::var("OUT_DIR").unwrap()).join("themes.rs"), code).unwrap();
}

fn code_of(c: color::Color) -> String {
    format!("Color::hex({:#08x})", (c.r as u32) << 16 | (c.g as u32) << 8 | c.b as u32)
}
