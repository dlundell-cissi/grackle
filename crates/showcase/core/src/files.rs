//! Reads the theme files of showcase, puts the hand-made overrides over the generated themes, adds gpui-kit's and those
//! that are all made by hand, and checks the result.

use crate::{Color, GRAPHICS, TEXT};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

const OVERRIDE: &str = "-override.json";

/// A theme with its overrides in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Final {
    pub name: String,
    /// What the file is called, if it has a light and a dark theme: these are two styles of one. Otherwise it is `name`.
    pub family: String,
    /// Whether it is one of gpui-kit's own.
    pub gpui_kit: bool,
    /// `None` if Gogh names nobody.
    pub author: Option<String>,
    pub url: Option<String>,
    pub dark: bool,
    /// What gpui-kit calls a `ThemeConfig`.
    pub config: Value,
}

/// What is in a `themes` folder.
#[derive(Debug)]
pub struct Loaded {
    /// By family, and the light one first.
    pub themes: Vec<Final>,
    /// What is hard to see in the themes that are made by hand. Their colours are as somebody wants them, so this is no
    /// error.
    pub warnings: Vec<String>,
}

/// The name of a theme's files: lower case, with "-" for everything that isn't a-z or 0-9.
pub fn slug(name: &str) -> String {
    let mut slug = String::new();
    for c in name.chars() {
        match c.to_ascii_lowercase() {
            c @ ('a'..='z' | '0'..='9') => slug.push(c),
            _ if slug.is_empty() || slug.ends_with('-') => {}
            _ => slug.push('-'),
        }
    }
    slug.trim_end_matches('-').into()
}

/// The final themes, or everything that is wrong with the folder.
pub fn load(themes: &Path) -> Result<Loaded, Vec<String>> {
    let schema = Schema::read(&themes.join(".theme-schema.json")).map_err(|e| vec![e])?;
    let mut problems = Vec::new();
    let mut sets = whole_sets(themes, "generated", Some(&schema), &mut problems)?;
    let own = whole_sets(themes, "showcase", Some(&schema), &mut problems)?;
    let kit = whole_sets(themes, "gpui-kit", None, &mut problems)?;
    // gpui-kit's are made for windows, so they go before those that are made from a terminal's colours
    let taken: BTreeSet<_> = kit.values().flat_map(names).collect();
    let is_taken = |set: &Value| !names(set).is_disjoint(&taken);
    for (file, path) in list(&themes.join("overrides")).map_err(|e| vec![e])? {
        // keeps the empty folder in git
        if file == ".gitkeep" {
            continue;
        }
        let merged = read(&path).map_err(|e| vec![e]).and_then(|over| {
            let found = schema.check(&over, true);
            if !found.is_empty() {
                return Err(found);
            }
            let slug = file.strip_suffix(OVERRIDE).ok_or(vec![format!("the name doesn't end in {OVERRIDE}")])?;
            let set = sets.get_mut(slug).ok_or(vec![format!("there is no theme generated/{slug}.json")])?;
            if is_taken(set) {
                return Err(vec!["gpui-kit has a theme with this name, and that is the one used".into()]);
            }
            merge(set, &over)
        });
        problems.extend(merged.err().into_iter().flatten().map(|p| format!("overrides/{file}: {p}")));
    }

    let (mut all, mut warnings) = (Vec::new(), Vec::new());
    for (slug, set) in &sets {
        let found = schema.check(set, false);
        problems.extend(found.into_iter().map(|p| format!("{slug} with its override: {p}")));
    }
    sets.retain(|_, set| !is_taken(set));
    let mut seen = BTreeSet::new();
    for (source, sets) in [(Source::Gogh, &sets), (Source::Kit, &kit), (Source::Own, &own)] {
        for set in sets.values() {
            let names = names(set);
            problems.extend(names.intersection(&seen).map(|n| format!("two themes are called {n}")));
            seen.extend(names);
            for config in configs(set) {
                let name = text(config, "name").unwrap_or_default();
                let hard_to_see = || validate(config).into_iter().map(|p| format!("{name}: {p}"));
                match source {
                    Source::Gogh => problems.extend(hard_to_see()),
                    Source::Own => warnings.extend(hard_to_see()),
                    // they leave out most colours, and gpui-kit has its own for those
                    Source::Kit => {}
                }
                all.push(Final {
                    family: family(set).unwrap_or(name.clone()),
                    gpui_kit: matches!(source, Source::Kit),
                    author: text(config, "author").or(text(set, "author")),
                    url: text(config, "url").or(text(set, "url")),
                    dark: config["mode"] == "dark",
                    config: config.clone(),
                    name,
                });
            }
        }
    }
    all.sort_by_key(|t| (t.family.to_lowercase(), t.dark));
    if problems.is_empty() {
        Ok(Loaded { themes: all, warnings })
    } else {
        Err(problems)
    }
}

enum Source {
    Gogh,
    Kit,
    Own,
}

fn text(value: &Value, key: &str) -> Option<String> {
    value[key].as_str().map(String::from)
}

fn configs(set: &Value) -> &[Value] {
    set["themes"].as_array().map(Vec::as_slice).unwrap_or_default()
}

/// The name of the file's themes, if they are a light and a dark one.
fn family(set: &Value) -> Option<String> {
    let modes: Vec<_> = configs(set).iter().filter_map(|c| c["mode"].as_str()).collect();
    matches!(modes[..], ["light", "dark"] | ["dark", "light"]).then(|| text(set, "name")).flatten()
}

/// All names that a theme of this file can be chosen by.
fn names(set: &Value) -> BTreeSet<String> {
    configs(set).iter().filter_map(|c| text(c, "name")).chain(family(set)).collect()
}

/// The complete theme files in one of the folders, by the name of the file without its ending.
fn whole_sets(themes: &Path, folder: &str, schema: Option<&Schema>, problems: &mut Vec<String>) -> Result<BTreeMap<String, Value>, Vec<String>> {
    let mut sets = BTreeMap::new();
    for (file, path) in list(&themes.join(folder)).map_err(|e| vec![e])? {
        let Some(slug) = file.strip_suffix(".json") else {
            problems.push(format!("{folder}/{file}: not a .json file"));
            continue;
        };
        let found = read(&path).map_err(|e| vec![e]).and_then(|set| {
            let found = schema.map(|s| s.check(&set, false)).unwrap_or_default();
            if found.is_empty() { Ok(set) } else { Err(found) }
        });
        match found {
            Ok(set) => drop(sets.insert(slug.to_string(), set)),
            Err(found) => problems.extend(found.into_iter().map(|p| format!("{folder}/{file}: {p}"))),
        }
    }
    Ok(sets)
}

/// The files in a folder with their names, in order.
fn list(dir: &Path) -> Result<BTreeMap<String, PathBuf>, String> {
    let files = fs::read_dir(dir).and_then(|entries| {
        let file = |e: fs::DirEntry| (e.file_name().to_string_lossy().into_owned(), e.path());
        entries.map(|e| e.map(file)).collect()
    });
    files.map_err(|e| format!("{}: {e}", dir.display()))
}

fn read(path: &Path) -> Result<Value, String> {
    let text = fs::read_to_string(path).map_err(|e| e.to_string())?;
    serde_json::from_str(&text).map_err(|e| e.to_string())
}

/// Puts an override over the theme set of the same file name. Both fit the schema.
pub fn merge(set: &mut Value, over: &Value) -> Result<(), Vec<String>> {
    let mut problems = Vec::new();
    let name = set["name"].clone();
    for (key, value) in over.as_object().into_iter().flatten() {
        match key.as_str() {
            "$schema" | "themes" => {}
            "name" if *value == name => {}
            "name" => problems.push(format!("the name is {value}, but this file is for {name}")),
            // as in a copy of the generated file
            _ if set.get(key) == Some(value) => {}
            _ => problems.push(format!("{key} can't be overridden, so it has to be the same as in the theme or left out")),
        }
    }
    let entries = over["themes"].as_array().map(Vec::as_slice).unwrap_or_default();
    if entries.is_empty() {
        problems.push("it has no themes".into());
    }
    let mut seen = Vec::new();
    for entry in entries {
        let id = (&entry["name"], &entry["mode"]);
        let [Some(name), Some(mode)] = [id.0, id.1].map(Value::as_str) else {
            problems.push("a theme needs its name and its mode".into());
            continue;
        };
        if seen.contains(&id) {
            problems.push(format!("{name} is there twice with the mode {mode}"));
            continue;
        }
        seen.push(id);
        let configs = set["themes"].as_array_mut().map(Vec::as_mut_slice).unwrap_or_default();
        if !configs.iter().any(|c| c["name"] == name) {
            problems.push(format!("there is no theme {name} in this file's theme"));
        } else if let Some(config) = configs.iter_mut().find(|c| c["name"] == name && c["mode"] == mode) {
            put_over(config, entry);
        } else {
            problems.push(format!("{name} has no {mode} mode"));
        }
    }
    if problems.is_empty() { Ok(()) } else { Err(problems) }
}

/// Objects are merged key by key, so that `highlight.syntax` keeps what isn't named, and other values are replaced.
fn put_over(value: &mut Value, over: &Value) {
    match (value, over) {
        (Value::Object(value), Value::Object(over)) => {
            for (key, over) in over {
                put_over(value.entry(key).or_insert(Value::Null), over);
            }
        }
        (value, over) => *value = over.clone(),
    }
}

/// Text and what is behind it, from the bottom up.
const TEXTS: &[(&str, &[&str])] = &[
    ("foreground", &["background"]),
    ("foreground", &["title_bar.background"]),
    ("foreground", &["background", "selection.background"]),
    ("foreground", &["background", "list.background"]),
    ("foreground", &["background", "list.even.background"]),
    ("foreground", &["background", "list.hover.background"]),
    ("foreground", &["background", "list.active.background"]),
    ("foreground", &["background", "table.background"]),
    ("foreground", &["background", "table.even.background"]),
    ("foreground", &["background", "table.hover.background"]),
    ("foreground", &["background", "table.active.background"]),
    ("muted.foreground", &["background"]),
    ("muted.foreground", &["background", "muted.background"]),
    ("muted.foreground", &["background", "popover.background"]),
    ("primary.foreground", &["background", "primary.background"]),
    ("primary.foreground", &["background", "primary.hover.background"]),
    ("primary.foreground", &["background", "primary.active.background"]),
    ("secondary.foreground", &["background", "secondary.background"]),
    ("secondary.foreground", &["background", "secondary.hover.background"]),
    ("secondary.foreground", &["background", "secondary.active.background"]),
    ("accent.foreground", &["background", "accent.background"]),
    ("popover.foreground", &["background", "popover.background"]),
    ("tab.foreground", &["background", "tab_bar.background", "tab.background"]),
    ("tab.active.foreground", &["background", "tab_bar.background", "tab.active.background"]),
    ("table.head.foreground", &["background", "table.head.background"]),
    ("table.foot.foreground", &["background", "table.foot.background"]),
    ("sidebar.foreground", &["background", "sidebar.background"]),
    ("sidebar.accent.foreground", &["background", "sidebar.background", "sidebar.accent.background"]),
    (
        "sidebar.primary.foreground",
        &["background", "sidebar.background", "sidebar.primary.background"],
    ),
    ("group_box.foreground", &["background", "group_box.background"]),
    ("description_list.label.foreground", &["background", "description_list.label.background"]),
    ("danger.foreground", &["background", "danger.background"]),
    ("danger.foreground", &["background", "danger.hover.background"]),
    ("danger.foreground", &["background", "danger.active.background"]),
    ("warning.foreground", &["background", "warning.background"]),
    ("warning.foreground", &["background", "warning.hover.background"]),
    ("warning.foreground", &["background", "warning.active.background"]),
    ("success.foreground", &["background", "success.background"]),
    ("success.foreground", &["background", "success.hover.background"]),
    ("success.foreground", &["background", "success.active.background"]),
    ("info.foreground", &["background", "info.background"]),
    ("info.foreground", &["background", "info.hover.background"]),
    ("info.foreground", &["background", "info.active.background"]),
    ("link", &["background"]),
    ("list.highlight.foreground", &["background", "list.background"]),
    ("list.highlight.foreground", &["background", "list.even.background"]),
    ("list.highlight.foreground", &["background", "list.hover.background"]),
    ("list.highlight.foreground", &["background", "list.active.background"]),
    ("list.highlight.foreground", &["background", "table.active.background"]),
];

/// Lines, and what is beside them.
const LINES: &[(&str, &[&str])] = &[
    ("border", &["background"]),
    ("border", &["background", "popover.background"]),
    ("input.border", &["background"]),
    ("ring", &["background"]),
    ("ring", &["background", "popover.background"]),
    ("drag.border", &["background"]),
    ("list.active.border", &["background"]),
    ("table.active.border", &["background"]),
    ("table.row.border", &["background", "table.background"]),
    ("sidebar.border", &["background"]),
    ("title_bar.border", &["title_bar.background"]),
    ("window.border", &["background"]),
];

/// What is hard to see in a theme that fits the schema: the key, what is behind it, and the ratio.
pub fn validate(config: &Value) -> Vec<String> {
    let colors = &config["colors"];
    let color = |key: &str| -> Result<(Color, f32), String> {
        let value = colors[key].as_str().ok_or_else(|| format!("{key} is missing"))?;
        let (color, opacity) = Color::parse_with_opacity(value).ok_or_else(|| format!("{key} is no colour"))?;
        // gpui-kit limits these itself
        let most = if ["list.active.background", "table.active.background"].contains(&key) {
            0.2
        } else {
            1.
        };
        Ok((color, opacity.min(most)))
    };
    let ratio = |front: &str, backs: &[&str]| -> Result<f32, String> {
        let mut back = Color::WHITE;
        for (ix, key) in backs.iter().enumerate() {
            let (color, opacity) = color(key)?;
            if ix == 0 && opacity < 1. {
                return Err(format!("{key} must be opaque"));
            }
            back = back.mix(color, opacity);
        }
        let (front, opacity) = color(front)?;
        Ok(back.mix(front, opacity).contrast(back))
    };
    let mut problems = Vec::new();
    for (pairs, least) in [(TEXTS, TEXT), (LINES, GRAPHICS)] {
        for (front, backs) in pairs {
            match ratio(front, backs) {
                Ok(found) if found >= least => {}
                // rounded down, so that it never says 4.50 of what is too little
                Ok(found) => problems.push(format!(
                    "{front} on {} has a contrast of {:.2}, and needs {least}",
                    backs[backs.len() - 1],
                    (found * 100.).floor() / 100.
                )),
                Err(e) => problems.push(e),
            }
        }
    }
    problems.dedup();
    problems
}

/// gpui-kit's JSON schema for its theme files. This knows only the words of JSON Schema that are in there.
pub struct Schema(Value);

impl Schema {
    pub fn read(path: &Path) -> Result<Schema, String> {
        read(path).map(Schema).map_err(|e| format!("{}: {e}", path.display()))
    }

    /// Everything in a file that doesn't fit. A `partial` one needn't have the required keys, but it can't have null
    /// either, because that would look as if it deleted something.
    ///
    /// Unlike the schema alone, this refuses keys that aren't in it, and colours that aren't written as `#rrggbb`.
    pub fn check(&self, file: &Value, partial: bool) -> Vec<String> {
        let mut problems = Vec::new();
        self.check_at(&self.0, file, "", partial, &mut problems);
        problems
    }

    fn check_at(&self, schema: &Value, value: &Value, at: &str, partial: bool, problems: &mut Vec<String>) {
        if let Some(target) = schema["$ref"].as_str() {
            let target = target.strip_prefix('#').and_then(|path| self.0.pointer(path));
            let target = target.expect("the schema refers to something in it");
            return self.check_at(target, value, at, partial, problems);
        }
        let here = if at.is_empty() { "the file" } else { at };
        if partial && value.is_null() {
            return problems.push(format!("{here} is null, but an override can't delete anything"));
        }
        if let Some(choices) = schema["anyOf"].as_array() {
            // these are all "this or null"
            let choice = choices.iter().find(|c| (c["type"] == "null") == value.is_null());
            return self.check_at(choice.expect("a choice with null"), value, at, partial, problems);
        }
        let is = |name: &str| match name {
            "object" => value.is_object(),
            "array" => value.is_array(),
            "string" => value.is_string(),
            "number" => value.is_number(),
            "boolean" => value.is_boolean(),
            "null" => value.is_null(),
            other => panic!("the schema has the unknown type {other}"),
        };
        let kinds: Vec<_> = match &schema["type"] {
            Value::Array(kinds) => kinds.iter().filter_map(Value::as_str).collect(),
            kind => kind.as_str().into_iter().collect(),
        };
        if !kinds.iter().any(|k| is(k)) {
            return problems.push(format!("{here} is {value}, and not {}", kinds.join(" or ")));
        }
        if let Some(allowed) = schema["enum"].as_array()
            // 700.0 is 700
            && !allowed.iter().any(|a| a == value || a.as_f64().is_some_and(|a| value.as_f64() == Some(a)))
        {
            problems.push(format!("{here} is {value}, and not one of {}", schema["enum"]));
        }
        // the one pattern in the schema is that of a colour, and the values under "colors" have none
        if (schema.get("pattern").is_some() || at.contains("colors."))
            && let Some(text) = value.as_str()
            && Color::parse_with_opacity(text).is_none()
        {
            problems.push(format!("{here} is {value}, and not a colour such as \"#1d1f21\""));
        }
        if let Some(values) = value.as_array() {
            for (ix, value) in values.iter().enumerate() {
                let name = value["name"].as_str().map(String::from).unwrap_or(format!("{at}[{ix}]"));
                self.check_at(&schema["items"], value, &name, partial, problems);
            }
        }
        if let Some(values) = value.as_object() {
            self.check_object(schema, values, at, partial, problems);
        }
    }

    fn check_object(&self, schema: &Value, values: &Map<String, Value>, at: &str, partial: bool, problems: &mut Vec<String>) {
        let path = |key: &str| {
            if at.is_empty() {
                key.to_string()
            } else {
                format!("{at}: {key}").replace(": colors: ", ": colors.")
            }
        };
        for (key, value) in values {
            match schema["properties"].get(key) {
                Some(schema) => self.check_at(schema, value, &path(key), partial, problems),
                // lets editors complete the keys
                None if at.is_empty() && key == "$schema" => {}
                None => problems.push(format!("{} is an unknown key", path(key))),
            }
        }
        if !partial {
            let required = schema["required"].as_array().into_iter().flatten().filter_map(Value::as_str);
            problems.extend(required.filter(|k| !values.contains_key(*k)).map(|k| format!("{} is missing", path(k))));
        }
    }
}
