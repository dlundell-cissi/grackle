//! Icons for files and folders. They come from an icon theme: the desktop's, one that the user chose, or
//! Grackle's own, `BUILT_IN`. Which icon a file has depends on its name only, and the list of file types is
//! the desktop's (shared-mime-info).

use crate::files;
use crate::theme::{self, Colors, SYSTEM};
use gpui_icons::LucideIcon;
use gpui_kit::{AnyElement, App, Global, Image, ImageFormat, RenderImage, Rgba, SharedString, SvgSize, div, img, prelude::*, px, rgb};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// Lucide's icons, from gpui-icons, with a colour for each kind of file as in rustyfiles. See ATTRIBUTION.md.
pub const BUILT_IN: &str = "Default";

/// Only names, without icons.
pub const NONE: &str = "None";

/// Every theme has this one as its last parent.
const LAST: &str = "hicolor";

/// Bigger files aren't icons.
const MAX_BYTES: u64 = 4 << 20;

/// By the names an icon can have, and its size in pixels. None is one that the theme lacks.
type Drawn = HashMap<(Vec<String>, u32), Option<Arc<RenderImage>>>;

/// The icons in use.
#[derive(Default)]
pub struct Icons {
    /// `SYSTEM`, `BUILT_IN`, `NONE` or the folder name of a theme. Empty is `BUILT_IN`.
    chosen: SharedString,
    /// The desktop's theme, by its folder name.
    desktop: Option<String>,
    /// None is `BUILT_IN` or `NONE`.
    files: Option<Arc<IconTheme>>,
    programs: Arc<IconTheme>,
    types: Option<Types>,
    drawn: RefCell<Drawn>,
}

impl Global for Icons {}

/// A theme for the list.
pub struct Installed {
    pub id: SharedString,
    pub name: SharedString,
}

/// What there is to choose from, in the parts that the list shows.
pub fn choices() -> Vec<Vec<Installed>> {
    let own = [(NONE, "No Icons"), (BUILT_IN, BUILT_IN), (SYSTEM, SYSTEM)];
    let own = own.map(|(id, name)| {
        vec![Installed {
            id: id.into(),
            name: name.into(),
        }]
    });
    own.into_iter().chain([installed()]).filter(|part| !part.is_empty()).collect()
}

/// The system's themes and the user's own, by name.
fn installed() -> Vec<Installed> {
    installed_in(&theme_dirs())
}

fn installed_in(bases: &[PathBuf]) -> Vec<Installed> {
    let folders = bases.iter().filter_map(|b| b.read_dir().ok()).flatten().flatten();
    let ids: HashSet<String> = folders.filter_map(|f| f.file_name().into_string().ok()).collect();
    let mut found: Vec<(String, String)> = ids
        .into_iter()
        // "default" is about mouse pointers, and its name is taken
        .filter(|id| ![LAST, "locolor", "default", "system", "none"].contains(&id.to_lowercase().as_str()))
        .filter_map(|id| {
            let index = Index::read(&id, bases)?;
            // GNOME hides its default theme from lists. One without folders has only mouse pointers.
            let shown = !index.hidden || id == "Adwaita";
            (shown && !index.dirs.is_empty()).then(|| (index.name.unwrap_or(id.clone()), id))
        })
        .collect();
    found.sort_by_key(|(name, id)| (name.to_lowercase(), id.clone()));
    let same = |name: &String| found.iter().filter(|(n, _)| n == name).count() > 1;
    found
        .iter()
        .map(|(name, id)| Installed {
            id: id.clone().into(),
            name: if same(name) { format!("{name} ({id})") } else { name.clone() }.into(),
        })
        .collect()
}

/// The theme in use, as in `Icons::chosen`.
pub fn current(cx: &App) -> SharedString {
    let chosen = cx.try_global::<Icons>().map(|i| i.chosen.clone());
    chosen.filter(|c| !c.is_empty()).unwrap_or(BUILT_IN.into())
}

/// Show another theme at once.
pub fn choose(id: &str, cx: &mut App) {
    cx.default_global::<Icons>().chosen = id.to_string().into();
    load(cx);
}

/// The desktop's theme or the colours changed.
pub fn restyle(desktop: Option<String>, cx: &mut App) {
    let icons = cx.default_global::<Icons>();
    if icons.desktop != desktop {
        icons.desktop = desktop;
        load(cx);
    } else {
        forget_drawn(cx);
    }
}

fn load(cx: &mut App) {
    let bases = theme_dirs();
    let icons = cx.default_global::<Icons>();
    let find = |id: &str| IconTheme::load(id, &bases).map(Arc::new);
    let desktop = icons.desktop.as_deref().and_then(find);
    icons.files = match icons.chosen.as_ref() {
        "" | BUILT_IN | NONE => None,
        SYSTEM => desktop.clone(),
        // the built-in ones too, if it isn't installed any more
        id => find(id),
    };
    // the built-in ones have none for programs
    icons.programs = icons.files.clone().or(desktop).or_else(|| find(LAST)).unwrap_or_default();
    forget_drawn(cx);
}

fn forget_drawn(cx: &mut App) {
    let drawn = cx.default_global::<Icons>().drawn.take();
    for image in drawn.into_values().flatten() {
        cx.drop_image(image, None);
    }
    cx.refresh_windows();
}

/// To find the icons of programs with, also on another thread.
pub fn for_programs(cx: &App) -> Arc<IconTheme> {
    cx.try_global::<Icons>().map(|i| i.programs.clone()).unwrap_or_default()
}

/// The icon of a file or folder, `size` wide. `scale` is the window's. None if the user wants none.
pub fn icon(path: &str, dir: bool, size: f32, scale: f32, cx: &App) -> Option<AnyElement> {
    if current(cx) == NONE {
        return None;
    }
    let name = path.rsplit('/').next().unwrap_or(path);
    let colors = theme::colors(cx);
    let image = cx.try_global::<Icons>().and_then(|icons| {
        let theme = icons.files.as_ref()?;
        let names = if dir {
            vec!["folder".to_string(), "inode-directory".to_string()]
        } else {
            icons.types.as_ref()?.icon_names(name)
        };
        let pixels = (size * scale).round().max(1.);
        let mut drawn = icons.drawn.borrow_mut();
        let image = drawn.entry((names, pixels as u32)).or_insert_with_key(|(names, pixels)| {
            let names: Vec<&str> = names.iter().map(String::as_str).collect();
            draw(&theme.find(&names, size.round() as u32, scale.ceil() as u32)?, *pixels, &colors, cx)
        });
        image.clone()
    });
    let place = div().flex_none().size(px(size));
    Some(match image {
        Some(image) => place.child(img(image).size_full()).into_any_element(),
        None => {
            let kind = if dir { Kind::Folder } else { Kind::of(name) };
            place
                .child(kind.icon().element().size_full().text_color(colors.of_icon(kind.color(&colors))))
                .into_any_element()
        }
    })
}

/// Read the list of file types, which takes a few milliseconds.
pub fn init(cx: &mut App) {
    cx.default_global::<Icons>().types = Some(Types::read(&files::data_dirs()));
}

fn draw(path: &Path, pixels: u32, colors: &Colors, cx: &App) -> Option<Arc<RenderImage>> {
    let info = path.metadata().ok()?;
    if !info.is_file() || info.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let drawn = if path.extension().is_some_and(|e| e == "png") {
        Image::from_bytes(ImageFormat::Png, bytes)
            .to_image_data(cx.svg_renderer())
            .map_err(|e| e.to_string())
    } else {
        let bytes = String::from_utf8(bytes).map_or_else(|e| e.into_bytes(), |text| in_colors(text, colors).into_bytes());
        let side = gpui_kit::DevicePixels(pixels as i32);
        let renderer = cx.svg_renderer();
        renderer
            .parse_svg(&bytes)
            .and_then(|svg| renderer.render_parsed(&svg, SvgSize::Size(gpui_kit::size(side, side))))
            .map_err(|e| e.to_string())
    };
    drawn.inspect_err(|e| eprintln!("grackle: {}: can't draw the icon: {e}", path.display())).ok()
}

/// KDE's icons have a style sheet with the names of colours in the colour scheme, for programs to replace.
fn in_colors(svg: String, c: &Colors) -> String {
    let range = svg.find("id=\"current-color-scheme\"").and_then(|at| {
        let start = at + svg[at..].find('>')? + 1;
        Some(start..start + svg[start..].find("</style>")?)
    });
    let Some(range) = range else { return svg };
    let hex = |c: Rgba| format!("#{:06x}", u32::from(c) >> 8);
    let (text, base, window, accent) = (hex(c.text), hex(c.base), hex(c.window), hex(c.progress));
    let mut style = String::new();
    for (name, color) in [
        ("Text", &text),
        ("Background", &window),
        ("Highlight", &accent),
        ("HighlightedText", &text),
        ("ViewText", &text),
        ("ViewBackground", &base),
        ("ViewHover", &accent),
        ("ViewFocus", &accent),
        ("ButtonText", &text),
        ("ButtonBackground", &window),
        ("ButtonHover", &accent),
        ("ButtonFocus", &accent),
        ("Accent", &accent),
        ("PositiveText", &"#27ae60".to_string()),
        ("NeutralText", &"#f67400".to_string()),
        ("NegativeText", &hex(c.error_text)),
    ] {
        style += &format!(".ColorScheme-{name}{{color:{color};}}");
    }
    format!("{}{style}{}", &svg[..range.start], &svg[range.end..])
}

/// Where themes are, the user's own first.
fn theme_dirs() -> Vec<PathBuf> {
    let own = std::env::home_dir().map(|h| h.join(".icons"));
    own.into_iter().chain(files::data_dirs().iter().map(|d| d.join("icons"))).collect()
}

/// A folder of a theme, for one size.
#[derive(Clone, Debug, PartialEq)]
struct Dir {
    path: String,
    scale: u32,
    /// The sizes it is made for.
    min: u32,
    max: u32,
}

impl Dir {
    /// How far its icons are from the wanted size, in pixels.
    fn distance(&self, size: u32, scale: u32) -> u32 {
        if self.scale == scale && (self.min..=self.max).contains(&size) {
            return 0;
        }
        let wanted = size * scale;
        let (min, max) = (self.min * self.scale, self.max * self.scale);
        // 1 more, so that the right scale wins
        1 + min.saturating_sub(wanted).max(wanted.saturating_sub(max))
    }
}

/// `index.theme` of a theme.
#[derive(Default)]
struct Index {
    name: Option<String>,
    hidden: bool,
    parents: Vec<String>,
    dirs: Vec<Dir>,
}

impl Index {
    fn read(id: &str, bases: &[PathBuf]) -> Option<Index> {
        // only a name, not a path to elsewhere
        if id.is_empty() || id.starts_with('.') || id.contains('/') {
            return None;
        }
        let text = bases.iter().find_map(|b| std::fs::read(b.join(id).join("index.theme")).ok())?;
        Some(Index::parse(&String::from_utf8_lossy(&text)))
    }

    fn parse(text: &str) -> Index {
        let mut groups: HashMap<&str, HashMap<&str, &str>> = HashMap::new();
        let mut group = "";
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                group = name;
            } else if let Some((key, value)) = line.split_once('=') {
                groups.entry(group).or_default().insert(key.trim(), value.trim());
            }
        }
        let empty = HashMap::new();
        let main = groups.get("Icon Theme").unwrap_or(&empty);
        let list = |key| {
            let list = main.get(key).copied().unwrap_or_default();
            list.split(',').map(str::trim).filter(|s| !s.is_empty())
        };
        let dirs = list("Directories").chain(list("ScaledDirectories")).filter_map(|path| {
            let keys = groups.get(path)?;
            // more would overflow, and no icon is that big
            let number = |key| keys.get(key)?.parse::<u32>().ok().map(|n| n.min(10_000));
            let size = number("Size")?;
            let (min, max) = match keys.get("Type").copied() {
                Some("Fixed") => (size, size),
                Some("Scalable") => (number("MinSize").unwrap_or(size), number("MaxSize").unwrap_or(size)),
                _ => {
                    let threshold = number("Threshold").unwrap_or(2);
                    (size.saturating_sub(threshold), size + threshold)
                }
            };
            Some(Dir {
                path: path.into(),
                scale: number("Scale").unwrap_or(1).max(1),
                min,
                max,
            })
        });
        Index {
            name: main.get("Name").filter(|n| !n.is_empty()).map(|n| n.to_string()),
            hidden: main.get("Hidden").is_some_and(|h| h.eq_ignore_ascii_case("true")),
            parents: list("Inherits").map(String::from).collect(),
            dirs: dirs.collect(),
        }
    }
}

/// A theme and those it inherits from, in the order to search them.
#[derive(Default)]
pub struct IconTheme {
    themes: Vec<Vec<(PathBuf, Dir)>>,
    /// For icons that belong to no theme.
    bases: Vec<PathBuf>,
}

impl IconTheme {
    fn load(id: &str, bases: &[PathBuf]) -> Option<IconTheme> {
        let mut theme = IconTheme {
            themes: Vec::new(),
            bases: bases.to_vec(),
        };
        theme.add(id, bases, &mut HashSet::from([LAST.to_string()]));
        if theme.themes.is_empty() && id != LAST {
            return None;
        }
        theme.add(LAST, bases, &mut HashSet::new());
        Some(theme)
    }

    fn add(&mut self, id: &str, bases: &[PathBuf], seen: &mut HashSet<String>) {
        if !seen.insert(id.to_string()) {
            return;
        }
        let Some(index) = Index::read(id, bases) else { return };
        // a theme can be spread over several places
        let folders: Vec<_> = bases.iter().map(|b| b.join(id)).filter(|f| f.is_dir()).collect();
        let dirs = index.dirs.iter().flat_map(|dir| folders.iter().map(move |f| (f.join(&dir.path), dir.clone())));
        self.themes.push(dirs.filter(|(path, _)| path.is_dir()).collect());
        if id != LAST {
            index.parents.iter().for_each(|parent| self.add(parent, bases, seen));
        }
    }

    /// The first of `names` that the theme has, else that its parents have.
    fn find(&self, names: &[&str], size: u32, scale: u32) -> Option<PathBuf> {
        self.themes.iter().find_map(|dirs| {
            let mut dirs: Vec<_> = dirs.iter().map(|(path, dir)| (dir.distance(size, scale), path)).collect();
            dirs.sort_by_key(|(distance, _)| *distance);
            names.iter().find_map(|name| dirs.iter().find_map(|(_, dir)| image_in(dir, name)))
        })
    }

    /// The icon of a program, by the name in its desktop entry.
    pub fn program(&self, name: &str) -> Option<PathBuf> {
        // twice the size in the menu, for screens with a high resolution
        self.find(&[name], 32, 1).or_else(|| {
            let bases = self.bases.iter().map(PathBuf::as_path).chain([Path::new("/usr/share/pixmaps")]);
            bases.into_iter().find_map(|dir| image_in(dir, name))
        })
    }
}

/// GPUI can't draw the old xpm files.
fn image_in(dir: &Path, name: &str) -> Option<PathBuf> {
    ["svg", "png"].iter().map(|e| dir.join(format!("{name}.{e}"))).find(|p| p.is_file())
}

/// The file types that the desktop knows.
#[derive(Default)]
struct Types {
    /// Type and weight, by whole name or by ending. Those in `exact` depend on upper and lower case.
    names: HashMap<String, (u32, String)>,
    exact: HashMap<String, (u32, String)>,
    endings: HashMap<String, (u32, String)>,
    icons: HashMap<String, String>,
    generic_icons: HashMap<String, String>,
    parents: HashMap<String, String>,
}

impl Types {
    fn read(data_dirs: &[PathBuf]) -> Types {
        let mut types = Types::default();
        let mut closed = HashSet::new();
        for dir in data_dirs.iter().map(|d| d.join("mime")) {
            let text = |name: &str| std::fs::read_to_string(dir.join(name)).unwrap_or_default();
            types.add_globs(&text("globs2"), &mut closed);
            for (map, name, between) in [
                (&mut types.icons, "icons", ':'),
                (&mut types.generic_icons, "generic-icons", ':'),
                (&mut types.parents, "subclasses", ' '),
            ] {
                for (kind, value) in text(name).lines().filter_map(|l| l.split_once(between)) {
                    map.entry(kind.into()).or_insert(value.into());
                }
            }
        }
        types
    }

    /// Lines are "50:text/x-csrc:*.c:cs". `closed` are types that don't take names from later files.
    fn add_globs(&mut self, text: &str, closed: &mut HashSet<String>) {
        let mut close = Vec::new();
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let mut parts = line.split(':');
            let (Some(weight), Some(kind), Some(glob)) = (parts.next(), parts.next(), parts.next()) else {
                continue;
            };
            let Ok(weight) = weight.parse::<u32>() else { continue };
            if glob == "__NOGLOBS__" {
                close.push(kind.to_string());
                continue;
            }
            let ending = glob.strip_prefix("*.");
            let key = ending.unwrap_or(glob);
            // the few others, such as "README*", aren't worth it
            if key.contains(['*', '?', '[']) || closed.contains(kind) {
                continue;
            }
            let exact = parts.next().is_some_and(|flags| flags.split(',').any(|f| f == "cs"));
            let (map, key) = match (exact, ending) {
                (true, _) => (&mut self.exact, glob.to_string()),
                (false, Some(_)) => (&mut self.endings, key.to_lowercase()),
                (false, None) => (&mut self.names, key.to_lowercase()),
            };
            let known = map.entry(key).or_insert((0, String::new()));
            if weight > known.0 {
                *known = (weight, kind.into());
            }
        }
        closed.extend(close);
    }

    fn of(&self, name: &str) -> Option<&str> {
        let lower = name.to_lowercase();
        // the longest ending first: "tar.gz" before "gz"
        let endings = |name: &str| name.match_indices('.').map(|(at, _)| at + 1).collect::<Vec<_>>();
        let found = self
            .exact
            .get(name)
            .or_else(|| self.names.get(&lower))
            .or_else(|| endings(name).into_iter().find_map(|at| self.exact.get(&format!("*.{}", &name[at..]))))
            .or_else(|| endings(&lower).into_iter().find_map(|at| self.endings.get(&lower[at..])));
        found.map(|(_, kind)| kind.as_str())
    }

    /// The names that the icon of a file can have, the best first.
    fn icon_names(&self, name: &str) -> Vec<String> {
        let mut names = Vec::new();
        let mut kind = self.of(name);
        // a type can be a special case of another, as a script is of plain text
        for _ in 0..4 {
            let Some(k) = kind else { break };
            names.extend(self.icons.get(k).cloned());
            names.push(k.replace('/', "-"));
            names.extend(self.generic_icons.get(k).cloned());
            names.extend(k.split_once('/').map(|(media, _)| format!("{media}-x-generic")));
            kind = self.parents.get(k).map(String::as_str);
        }
        names.extend(["unknown", "application-octet-stream", "text-x-generic"].map(String::from));
        names
    }
}

/// The kinds of files that the built-in icons tell apart. They, their endings and their colours are those
/// of rustyfiles, plus a few endings that Linux has.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Folder,
    Image,
    Video,
    Audio,
    Archive,
    Code,
    Document,
    Spreadsheet,
    Pdf,
    Program,
    Text,
    Other,
}

impl Kind {
    fn of(name: &str) -> Kind {
        let ending = name.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
        match ending.as_str() {
            "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "tif" | "tiff" | "ico" | "heic" | "heif" | "avif" | "svg" | "psd" | "psb" | "pdd" | "raw"
            | "cr2" | "cr3" | "nef" | "arw" | "dng" | "jfif" | "exr" | "jxl" | "jxr" | "wdp" | "xcf" | "kra" => Kind::Image,
            "mp4" | "mov" | "mkv" | "avi" | "wmv" | "webm" | "m4v" | "mpg" | "mpeg" | "flv" | "mxf" | "braw" | "r3d" | "m2ts" | "mts" | "3gp" | "prproj"
            | "aep" | "drp" | "ogv" => Kind::Video,
            "mp3" | "wav" | "flac" | "aac" | "ogg" | "m4a" | "wma" | "opus" | "aiff" | "aif" | "mid" => Kind::Audio,
            "zip" | "7z" | "rar" | "tar" | "gz" | "tgz" | "bz2" | "xz" | "zst" | "cab" | "iso" | "img" | "vhd" | "vhdx" | "deb" | "rpm" => Kind::Archive,
            "rs" | "c" | "h" | "cpp" | "hpp" | "cs" | "js" | "jsx" | "ts" | "tsx" | "py" | "go" | "java" | "kt" | "swift" | "rb" | "php" | "html" | "htm"
            | "css" | "scss" | "json" | "toml" | "yaml" | "yml" | "xml" | "sh" | "ps1" | "bat" | "cmd" | "lua" | "sql" | "vue" | "svelte" | "dart" | "zig"
            | "mjs" | "cjs" | "ini" | "cfg" | "lock" | "conf" => Kind::Code,
            "doc" | "docx" | "odt" | "rtf" | "udf" | "pages" | "ppt" | "pptx" | "key" | "odp" => Kind::Document,
            "xls" | "xlsx" | "csv" | "ods" | "numbers" => Kind::Spreadsheet,
            "pdf" => Kind::Pdf,
            "exe" | "msi" | "appx" | "msix" | "dll" | "sys" | "lnk" | "url" | "com" | "scr" | "appimage" | "desktop" | "so" => Kind::Program,
            "txt" | "md" | "log" | "nfo" | "srt" | "vtt" => Kind::Text,
            _ => Kind::Other,
        }
    }

    fn icon(self) -> LucideIcon {
        match self {
            Kind::Folder => LucideIcon::Folder,
            Kind::Image => LucideIcon::FileImage,
            Kind::Video => LucideIcon::FileVideoCamera,
            Kind::Audio => LucideIcon::FileMusic,
            Kind::Archive => LucideIcon::FileArchive,
            Kind::Code => LucideIcon::FileCode,
            Kind::Spreadsheet => LucideIcon::FileSpreadsheet,
            Kind::Document | Kind::Pdf | Kind::Text => LucideIcon::FileText,
            Kind::Program => LucideIcon::AppWindow,
            Kind::Other => LucideIcon::File,
        }
    }

    fn color(self, c: &Colors) -> Rgba {
        match self {
            // these two fit the theme
            Kind::Folder => c.folder,
            Kind::Other => c.file,
            Kind::Image => rgb(0xaf52de),
            Kind::Video => rgb(0xff375f),
            Kind::Audio => rgb(0xff9f0a),
            Kind::Archive => rgb(0xa2845e),
            Kind::Code => rgb(0x30b0c7),
            Kind::Document => rgb(0x0a84ff),
            Kind::Spreadsheet => rgb(0x30d158),
            Kind::Pdf => rgb(0xff453a),
            Kind::Program => rgb(0x5e5ce6),
            Kind::Text => rgb(0x7d8fb3),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui_kit::AssetSource;
    use std::fs;

    /// Removed at the end of the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("grackle-icons-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&path);
            Folder(path)
        }

        fn write(&self, path: &str, text: &str) {
            let path = self.0.join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, text).unwrap();
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn finding_icons() {
        let f = Folder::new("find");
        let (user, system) = (f.0.join("user"), f.0.join("system"));
        f.write(
            "system/one/index.theme",
            "[Icon Theme]\nName=One\nInherits=two,one\nDirectories=16,32,big\nScaledDirectories=16@2\n\
             [16]\nSize=16\nType=Fixed\n[16@2]\nSize=16\nScale=2\nType=Fixed\n[32]\nSize=32\nType=Fixed\n\
             [big]\nSize=64\nMinSize=48\nMaxSize=256\nType=Scalable\n",
        );
        f.write("system/two/index.theme", "[Icon Theme]\nName=Two\nHidden=true\nDirectories=a\n[a]\nSize=16\n");
        f.write("system/hicolor/index.theme", "[Icon Theme]\nName=Hicolor\nDirectories=a\n[a]\nSize=48\n");
        f.write("system/pointers/index.theme", "[Icon Theme]\nName=Pointers\n");
        f.write("user/Default/index.theme", "[Icon Theme]\nName=Taken\nDirectories=a\n[a]\nSize=16\n");
        f.write("user/mine/index.theme", "[Icon Theme]\nName=One\nDirectories=a\n[a]\nSize=16\n");
        for icon in [
            "one/16/folder.svg",
            "one/16@2/folder.svg",
            "one/32/folder.png",
            "one/big/folder.svg",
            "one/16/text.svg",
        ] {
            f.write(&format!("system/{icon}"), "");
        }
        for icon in ["two/a/text-rust.svg", "two/a/folder.svg", "hicolor/a/editor.png", "loose.svg"] {
            f.write(&format!("system/{icon}"), "");
        }
        // the user can add to a theme of the system
        f.write("user/one/16/extra.png", "");

        let bases = [user.clone(), system.clone()];
        let theme = IconTheme::load("one", &bases).unwrap();
        let find = |names: &[&str], size, scale| {
            let path = theme.find(names, size, scale)?;
            Some(path.strip_prefix(&f.0).unwrap().to_str().unwrap().to_string())
        };
        let is = |path: &str| Some(path.to_string());
        assert_eq!(find(&["folder"], 16, 1), is("system/one/16/folder.svg"));
        assert_eq!(find(&["folder"], 16, 2), is("system/one/16@2/folder.svg"));
        assert_eq!(find(&["folder"], 30, 1), is("system/one/32/folder.png"));
        assert_eq!(find(&["folder"], 100, 1), is("system/one/big/folder.svg"));
        assert_eq!(find(&["extra"], 16, 1), is("user/one/16/extra.png"));
        // a general icon of the theme goes before a special one of its parent
        assert_eq!(find(&["text-rust", "text"], 16, 1), is("system/one/16/text.svg"));
        assert_eq!(find(&["text-rust"], 16, 1), is("system/two/a/text-rust.svg"));
        assert_eq!(find(&["nothing"], 16, 1), None);
        assert_eq!(theme.program("editor"), Some(system.join("hicolor/a/editor.png")));
        assert_eq!(theme.program("loose"), Some(system.join("loose.svg")));

        for missing in ["none", "", "..", "../system/one"] {
            assert!(IconTheme::load(missing, &bases).is_none());
        }
        let list: Vec<_> = installed_in(&bases).iter().map(|i| (i.id.to_string(), i.name.to_string())).collect();
        let entry = |id: &str, name: &str| (id.to_string(), name.to_string());
        assert_eq!(list, [entry("mine", "One (mine)"), entry("one", "One (one)")]);
    }

    #[test]
    fn file_types() {
        let f = Folder::new("types");
        f.write("user/mime/globs2", "50:text/mine:*.rs\n50:text/x-c:__NOGLOBS__\n");
        f.write(
            "system/mime/globs2",
            "# x\n80:text/rust:*.rs\n50:text/x-c:*.c\n50:text/x-c++:*.C:cs\n50:application/gzip:*.gz\n\
             60:application/x-tar-gz:*.tar.gz\n50:text/x-make:Makefile\n50:text/x-readme:README*\n",
        );
        f.write("system/mime/generic-icons", "application/x-tar-gz:package-x-generic\n");
        f.write("system/mime/subclasses", "text/rust text/plain\n");
        let types = Types::read(&[f.0.join("user"), f.0.join("system")]);
        assert_eq!(types.of("main.RS"), Some("text/rust"));
        assert_eq!(types.of("a.b.tar.gz"), Some("application/x-tar-gz"));
        assert_eq!(types.of("a.gz"), Some("application/gzip"));
        assert_eq!(types.of("makefile"), Some("text/x-make"));
        assert_eq!(types.of("a.C"), Some("text/x-c++"));
        for unknown in ["a.c", "rs", "README.x", "", "å.", "İ.x"] {
            assert_eq!(types.of(unknown), None, "{unknown}");
        }
        assert_eq!(types.icon_names("a.tar.gz")[..2], ["application-x-tar-gz", "package-x-generic"]);
        assert_eq!(types.icon_names("a.rs")[..3], ["text-rust", "text-x-generic", "text-plain"]);
        assert_eq!(types.icon_names("a")[0], "unknown");
    }

    #[test]
    fn built_in_icons() {
        assert_eq!(Kind::of("Photo.JPG"), Kind::Image);
        assert_eq!(Kind::of("pdf"), Kind::Other);
        for kind in ["a", "a.png", "a.mp4", "a.mp3", "a.zip", "a.rs", "a.odt", "a.ods", "a.pdf", "a.exe", "a.txt"].map(Kind::of) {
            assert!(crate::Assets.load(kind.icon().asset_path()).unwrap().is_some(), "{kind:?}");
        }
        assert!(crate::Assets.load(Kind::Folder.icon().asset_path()).unwrap().is_some());
    }

    #[gpui_kit::test]
    fn drawing(cx: &mut gpui_kit::TestAppContext) {
        let f = Folder::new("draw");
        let svg = |style: &str| {
            format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 16 16\"><style type=\"text/css\" id=\"current-color-scheme\">{style}</style>\
                 <path class=\"ColorScheme-Text\" style=\"fill:currentColor\" d=\"M0 0H16V16H0z\"/></svg>"
            )
        };
        f.write("a.svg", &svg(".ColorScheme-Text{color:#ff0000;}"));
        f.write("bad.svg", "<svg");
        f.write("bad.png", "x");
        cx.update(|cx| {
            gpui_kit::init(cx);
            theme::apply(&theme::System::default(), cx);
            let c = theme::colors(cx);
            let image = draw(&f.0.join("a.svg"), 20, &c, cx).unwrap();
            assert_eq!(image.size(0).width.0, 20);
            // in the colour of the text, not in its own red
            let [r, g, b, _] = u32::from(c.text).to_be_bytes();
            assert_eq!(image.as_bytes(0).unwrap()[..4], [b, g, r, 255]);
            for bad in ["bad.svg", "bad.png", "none.svg"] {
                assert!(draw(&f.0.join(bad), 20, &c, cx).is_none());
            }
        });
    }
}
