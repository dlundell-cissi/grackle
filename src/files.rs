//! What the desktop does with a file for Grackle. The errors are for the status bar.

use crate::clipboard::file_uri;
use ashpd::desktop::ResponseError;
use ashpd::desktop::open_uri::OpenFileRequest;
use ashpd::{WindowIdentifier, zbus};
use futures::TryFutureExt;
use rustix::fs::{Access, Mode, OFlags, access, open};
use std::collections::HashMap;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Fails if `path` is gone; a search result can be older than the disk. A broken link still exists.
pub fn check(path: &Path) -> Result<(), String> {
    path.symlink_metadata().map(|_| ()).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => "The file is no longer there".to_string(),
        _ => format!("Can't reach the file: {e}"),
    })
}

/// See https://www.freedesktop.org/wiki/Specifications/file-manager-interface/
pub async fn show_properties(path: &Path) -> Result<(), String> {
    let uri = file_uri(path)?;
    let call = async {
        let bus = zbus::Connection::session().await?;
        let startup_id = "";
        bus.call_method(
            Some("org.freedesktop.FileManager1"),
            "/org/freedesktop/FileManager1",
            Some("org.freedesktop.FileManager1"),
            "ShowItemProperties",
            &([uri.as_str()].as_slice(), startup_id),
        )
        .await
    };
    call.await.map(|_| ()).map_err(|e: zbus::Error| format!("The file manager didn't answer: {e}"))
}

/// Start a terminal in `path`, or in its folder if it is a file. Blocks for a moment.
pub fn open_terminal(path: &Path) -> Result<(), String> {
    // the first one starts the desktop's or the user's preferred terminal
    const TERMINALS: [&str; 6] = ["xdg-terminal-exec", "konsole", "ptyxis", "gnome-terminal", "kgx", "xterm"];
    let dir = if path.is_dir() { path } else { path.parent().unwrap_or(path) };
    for terminal in TERMINALS {
        let mut command = Command::new(terminal);
        if terminal == "xdg-terminal-exec" {
            // a terminal that is already running doesn't see the working directory
            let mut arg = std::ffi::OsString::from("--dir=");
            arg.push(dir);
            command.arg(arg);
        }
        match start(command.current_dir(dir)) {
            Ok(()) => return Ok(()),
            // also when `dir` can't be entered, but then the others fail too
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(format!("Can't start {terminal}: {e}")),
        }
    }
    Err("Found no terminal to open".into())
}

/// Start a program that goes on without Grackle, and doesn't write to its terminal.
fn start(command: &mut Command) -> std::io::Result<()> {
    let mut child = quiet(command).process_group(0).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

fn quiet(command: &mut Command) -> &mut Command {
    command.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
}

/// With the token, the started program may put its window in front.
fn activate<'a>(command: &'a mut Command, token: Option<&str>) -> &'a mut Command {
    if let Some(token) = token {
        command.env("XDG_ACTIVATION_TOKEN", token).env("DESKTOP_STARTUP_ID", token);
    }
    command
}

/// An installed program, from its desktop entry.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    entry: PathBuf,
    pub name: String,
    /// An image file.
    pub icon: Option<PathBuf>,
    /// Is started over D-Bus, by this name.
    bus_name: Option<String>,
}

/// More than fit a menu are no help in choosing.
const MAX_PROGRAMS: usize = 15;

/// The programs that can open `path`, the default one first. Blocks for a moment.
pub fn programs(path: &Path) -> Vec<Program> {
    let gio = |args: &[&std::ffi::OsStr]| {
        // it translates its headings
        let out = Command::new("gio").args(args).env("LC_ALL", "C.UTF-8").output().ok()?;
        String::from_utf8(out.stdout).ok()
    };
    let info = gio(&["info".as_ref(), "-a".as_ref(), "standard::content-type".as_ref(), path.as_os_str()]);
    let Some(kind) = info
        .as_deref()
        .and_then(|i| i.lines().find_map(|l| l.trim().strip_prefix("standard::content-type: ")))
    else {
        return Vec::new();
    };
    let ids = gio(&["mime".as_ref(), kind.as_ref()]).map_or(Vec::new(), |out| program_ids(&out));
    let theme = icon_theme();
    ids.iter().filter_map(|id| program(id, theme.as_deref())).take(MAX_PROGRAMS).collect()
}

/// From the output of `gio mime`.
fn program_ids(out: &str) -> Vec<String> {
    let mut ids: Vec<String> = Vec::new();
    // the default comes at the end of the first line, the others are on lines of their own
    let default = out.lines().next().and_then(|l| l.rsplit(": ").next()).filter(|id| id.ends_with(".desktop"));
    let others = out.lines().filter_map(|l| l.strip_prefix('\t'));
    for id in default.into_iter().chain(others) {
        if !ids.iter().any(|i| i == id) {
            ids.push(id.to_string());
        }
    }
    ids
}

/// `$XDG_DATA_HOME` and `$XDG_DATA_DIRS`.
fn data_dirs() -> Vec<PathBuf> {
    let dirs = std::env::var_os("XDG_DATA_DIRS").filter(|d| !d.is_empty());
    let dirs = dirs.unwrap_or_else(|| "/usr/local/share:/usr/share".into());
    data_home().into_iter().chain(std::env::split_paths(&dirs)).collect()
}

fn data_home() -> Option<PathBuf> {
    let set = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|d| d.is_absolute());
    set.or_else(|| Some(std::env::home_dir()?.join(".local/share")))
}

fn program(id: &str, theme: Option<&str>) -> Option<Program> {
    // "foo-bar.desktop" can also be foo/bar.desktop
    let names = [id.to_string(), id.replacen('-', "/", 1)];
    let entry = data_dirs()
        .iter()
        .flat_map(|d| names.iter().map(move |n| d.join("applications").join(n)))
        .find(|p| p.is_file())?;
    let text = std::fs::read_to_string(&entry).ok()?;
    let keys = desktop_entry(&text);
    Some(Program {
        name: keys.get("Name")?.to_string(),
        icon: keys.get("Icon").and_then(|name| icon(name, theme)),
        bus_name: (keys.get("DBusActivatable") == Some(&"true")).then(|| id.trim_end_matches(".desktop").to_string()),
        entry,
    })
}

/// The keys of the main group; the others are for extra actions.
fn desktop_entry(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .map(str::trim)
        .skip_while(|l| *l != "[Desktop Entry]")
        .skip(1)
        .take_while(|l| !l.starts_with('['))
        .filter(|l| !l.starts_with('#'))
        .filter_map(|l| l.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect()
}

fn icon(name: &str, theme: Option<&str>) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(name.into());
    }
    // twice the size in the menu, for screens with a high resolution
    let find = |theme| freedesktop_icons::lookup(name).with_size(32).with_theme(theme).find();
    let path = theme.and_then(find).or_else(|| find("hicolor"))?;
    // GPUI can't draw the old xpm files
    path.extension().is_some_and(|e| e == "svg" || e == "png").then_some(path)
}

/// The name of the desktop's icon theme.
fn icon_theme() -> Option<String> {
    let kde = std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d == "KDE"));
    if kde {
        let config = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| Some(std::env::home_dir()?.join(".config")))?;
        let text = std::fs::read_to_string(config.join("kdeglobals")).unwrap_or_default();
        let theme = text.lines().skip_while(|l| l.trim() != "[Icons]").skip(1).take_while(|l| !l.starts_with('['));
        // KDE doesn't write down its default
        return Some(theme.filter_map(|l| l.strip_prefix("Theme=")).next().unwrap_or("breeze").to_string());
    }
    let out = Command::new("gsettings")
        .args(["get", "org.gnome.desktop.interface", "icon-theme"])
        .output()
        .ok()?;
    let theme = String::from_utf8(out.stdout).ok()?;
    Some(theme.trim().trim_matches('\'').to_string()).filter(|t| !t.is_empty())
}

/// Open `path` in `program`.
pub async fn open_in(program: &Program, path: &Path, token: Option<&str>) -> Result<(), String> {
    if let Some(name) = &program.bus_name {
        // `gio launch` would lose the token on the way
        let uri = file_uri(path)?;
        let object = format!("/{}", name.replace('.', "/").replace('-', "_"));
        let mut platform_data = HashMap::new();
        if let Some(token) = token {
            platform_data.insert("activation-token", zbus::zvariant::Value::from(token));
            platform_data.insert("desktop-startup-id", zbus::zvariant::Value::from(token));
        }
        let call = zbus::Connection::session().and_then(async |bus| {
            let uris = [uri.as_str()];
            let args = (uris.as_slice(), platform_data);
            bus.call_method(Some(name.as_str()), object.as_str(), Some("org.freedesktop.Application"), "Open", &args)
                .await
        });
        if call.await.is_ok() {
            return Ok(());
        }
    }
    // knows about programs that need a terminal, and all the rest that a desktop entry can say
    let mut command = Command::new("gio");
    command.arg("launch").arg(&program.entry).arg(path);
    let done = quiet(activate(&mut command, token)).process_group(0).status();
    match done {
        Ok(status) if status.success() => Ok(()),
        _ => Err(format!("Can't start {}", program.name)),
    }
}

/// A script for Nautilus, or a folder with some.
#[derive(Clone, Debug, PartialEq)]
pub enum Script {
    File(PathBuf),
    Folder(PathBuf, Vec<Script>),
}

/// The user's scripts for Nautilus.
pub fn scripts() -> Vec<Script> {
    data_home().map_or(Vec::new(), |d| scripts_in(&d.join("nautilus/scripts"), 4))
}

/// Like Nautilus, only what can be run, and no hidden files. `depth` stops at links that go round.
fn scripts_in(dir: &Path, depth: usize) -> Vec<Script> {
    let Ok(files) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut paths: Vec<_> = files.filter_map(|f| Some(f.ok()?.path())).collect();
    paths.sort_by_key(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase()));
    paths
        .into_iter()
        .filter(|p| p.file_name().is_some_and(|n| !n.to_string_lossy().starts_with('.')))
        .filter_map(|path| {
            let meta = path.metadata().ok()?;
            if meta.is_dir() {
                let scripts = if depth > 1 { scripts_in(&path, depth - 1) } else { Vec::new() };
                return (!scripts.is_empty()).then_some(Script::Folder(path, scripts));
            }
            (meta.permissions().mode() & 0o111 != 0).then_some(Script::File(path))
        })
        .collect()
}

/// Run a script the way Nautilus does it, in the folder of `clicked`, on all of `paths`. See
/// https://help.ubuntu.com/community/NautilusScriptsHowto
pub fn run_script(script: &Path, clicked: &Path, paths: &[PathBuf], token: Option<&str>) -> Result<(), String> {
    let dir = clicked.parent().unwrap_or(clicked);
    let mut selected = std::ffi::OsString::new();
    let mut uris = String::new();
    for path in paths {
        selected.push(path);
        selected.push("\n");
        uris += &file_uri(path)?;
        uris += "\n";
    }
    let mut command = Command::new(script);
    command
        // names in that folder, and full paths for files elsewhere
        .args(
            paths
                .iter()
                .map(|p| p.strip_prefix(dir).ok().filter(|p| !p.as_os_str().is_empty()).unwrap_or(p)),
        )
        .current_dir(dir)
        .env("NAUTILUS_SCRIPT_SELECTED_FILE_PATHS", selected)
        .env("NAUTILUS_SCRIPT_SELECTED_URIS", uris)
        .env("NAUTILUS_SCRIPT_CURRENT_URI", file_uri(dir)?);
    start(activate(&mut command, token)).map_err(|e| match e.kind() {
        std::io::ErrorKind::ArgumentListTooLong => "Too many files are selected for a script".to_string(),
        _ => format!("Can't run the script: {e}"),
    })
}

/// Let the user pick a program, in the desktop's own dialog.
pub async fn open_with(path: &Path, parent: Option<WindowIdentifier>) -> Result<(), String> {
    // the portal wants a file descriptor; with PATH it doesn't matter if the file can be read
    let file = open(path, OFlags::PATH | OFlags::CLOEXEC, Mode::empty()).map_err(|e| format!("Can't open the file: {e}"))?;
    let request = OpenFileRequest::default()
        .identifier(parent)
        .ask(true)
        // only matters to sandboxed programs, and fails if the user can't write to the file
        .writeable(access(path, Access::WRITE_OK).is_ok());
    let answer = async { request.send_file(&file).await?.response() };
    match answer.await {
        Ok(()) | Err(ashpd::Error::Response(ResponseError::Cancelled)) => Ok(()),
        Err(e) => Err(format!("Can't choose a program: {e}")),
    }
}

/// Blocks. `gio` comes with GLib, and picks the right trash folder for each disk.
pub fn trash(paths: &[PathBuf]) -> Result<(), String> {
    let mut result = Ok(());
    // a command line has a maximum length
    for paths in paths.chunks(200) {
        let out = Command::new("gio")
            .args(["trash", "--"])
            .args(paths)
            .output()
            .map_err(|e| format!("Can't run gio: {e}"))?;
        if !out.status.success() {
            // it goes on with the other files after an error
            let errors = String::from_utf8_lossy(&out.stderr);
            result = Err(format!("Not everything was moved to the trash. {}", errors.lines().next().unwrap_or_default()));
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_program_first() {
        let out =
            "Default application for “text/plain”: b.desktop\nRegistered applications:\n\ta.desktop\n\tb.desktop\nRecommended applications:\n\tb.desktop\n";
        assert_eq!(program_ids(out), ["b.desktop", "a.desktop"]);
        assert_eq!(program_ids("No default applications for “x/y”\nNo registered applications\n"), [""; 0]);
    }

    #[test]
    fn reads_only_the_main_group() {
        let keys = desktop_entry("# x\n[Desktop Entry]\nName = Ed\nName[sv]=Red\n#Icon=no\n[Desktop Action new]\nName=New Window\nIcon=new\n");
        assert_eq!((keys.get("Name"), keys.get("Icon")), (Some(&"Ed"), None));
    }

    #[test]
    fn scripts_get_what_nautilus_gives_them() {
        let dir = std::env::temp_dir().join(format!("grackle-scripts-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("sub/empty")).unwrap();
        for (name, mode) in [("b", 0o755), ("A", 0o755), ("not executable", 0o644), (".hidden", 0o755), ("sub/c", 0o755)] {
            let script =
                "#!/bin/sh\nprintf '%s|' \"$PWD\" \"$@\" \"$NAUTILUS_SCRIPT_SELECTED_FILE_PATHS\" \"$NAUTILUS_SCRIPT_CURRENT_URI\" > out.tmp; mv out.tmp out\n";
            std::fs::write(dir.join(name), script).unwrap();
            std::fs::set_permissions(dir.join(name), std::fs::Permissions::from_mode(mode)).unwrap();
        }
        let file = |name: &str| Script::File(dir.join(name));
        assert_eq!(
            scripts_in(&dir, 4),
            [file("A"), file("b"), Script::Folder(dir.join("sub"), vec![file("sub/c")])]
        );

        let paths = [dir.join("å 1"), PathBuf::from("/elsewhere")];
        run_script(&dir.join("b"), &paths[0], &paths, None).unwrap();
        let out = (0..200).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(10));
            std::fs::read_to_string(dir.join("out")).ok()
        });
        let d = dir.display();
        assert_eq!(out.unwrap(), format!("{d}|å 1|/elsewhere|{d}/å 1\n/elsewhere\n|file://{d}|"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
