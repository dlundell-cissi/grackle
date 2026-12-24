//! Puts files and text on the clipboard. GPUI's own clipboard only offers text, and what it holds
//! is gone once Grackle quits. So, like `wl-copy`, this leaves a small process behind that answers
//! paste requests until something else is copied.

use serde_json::{from_reader, to_writer};
use std::error::Error;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use url::Url;
use wl_clipboard_rs::copy::{MimeSource, MimeType, Options, Source};
use wl_clipboard_rs::paste;
use x11rb::connection::Connection;
use x11rb::protocol::Event;
use x11rb::protocol::xproto::{
    AtomEnum, ConnectionExt as _, CreateWindowAux, EventMask, PropMode, Property, SELECTION_NOTIFY_EVENT, SelectionNotifyEvent, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

/// The argument that starts Grackle as the process described above.
pub const HELPER_ARG: &str = "--serve-clipboard";

/// The same content in several formats: MIME type and data.
type Offer = Vec<(String, String)>;

pub fn text(text: &str) -> Offer {
    ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain"]
        .map(|mime| (mime.into(), text.into()))
        .into()
}

/// The files themselves, for a file manager to copy or move when it pastes. Other programs get the paths.
pub fn files(paths: &[PathBuf], cut: bool) -> Result<Offer, String> {
    let uris = paths.iter().map(|p| file_uri(p)).collect::<Result<Vec<_>, _>>()?;
    let mut offer = vec![
        ("text/uri-list".into(), uris.iter().map(|uri| format!("{uri}\r\n")).collect()),
        // how GNOME's and KDE's file managers tell a cut from a copy
        (
            "x-special/gnome-copied-files".into(),
            format!("{}\n{}", if cut { "cut" } else { "copy" }, uris.join("\n")),
        ),
    ];
    if cut {
        offer.push(("application/x-kde-cutselection".into(), "1".into()));
    }
    let paths: Vec<_> = paths.iter().map(|p| p.to_string_lossy()).collect();
    offer.extend(text(&paths.join("\n")));
    Ok(offer)
}

pub fn file_uri(path: &Path) -> Result<String, String> {
    Url::from_file_path(path).map(String::from).map_err(|_| "Not an absolute path".to_string())
}

/// Blocks until the clipboard has the content.
pub fn set(offer: &Offer) -> Result<(), String> {
    start_helper(offer).map_err(|e| format!("Can't copy: {e}"))
}

fn start_helper(offer: &Offer) -> io::Result<()> {
    use std::os::unix::process::CommandExt;
    // not current_exe(): that path is gone when Grackle was rebuilt or updated while running
    let mut child = Command::new("/proc/self/exe")
        .arg(HELPER_ARG)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        // Ctrl+C in the terminal that started Grackle shouldn't empty the clipboard
        .process_group(0)
        .current_dir("/")
        .spawn()?;
    to_writer(child.stdin.take().unwrap(), offer)?;
    let mut answer = String::new();
    child.stdout.take().unwrap().read_to_string(&mut answer)?;
    // it ends when something else is copied
    std::thread::spawn(move || child.wait());
    match answer.as_str() {
        "" => Ok(()),
        error => Err(io::Error::other(error.to_string())),
    }
}

/// The helper's `main`. Closing stdout tells Grackle that it is done, any text there is an error.
pub fn serve() {
    if let Err(e) = try_serve() {
        // stdout is closed once the content is offered, and then nobody listens
        let _ = write!(io::stdout(), "{e}");
    }
}

fn try_serve() -> Result<(), Box<dyn Error>> {
    let offer: Offer = from_reader(io::stdin())?;
    let sources = offer
        .iter()
        .map(|(mime, data)| MimeSource {
            source: Source::Bytes(data.as_bytes().into()),
            mime_type: MimeType::Specific(mime.clone()),
        })
        .collect();
    let mut options = Options::new();
    options.foreground(true).omit_additional_text_mime_types(true);
    match options.prepare_copy_multi(sources) {
        Ok(copy) => {
            close_stdout()?;
            Ok(copy.serve()?)
        }
        // GNOME has no Wayland protocol for this, but it shares the X11 clipboard with Wayland programs
        Err(_) => serve_x11(&offer),
    }
}

fn close_stdout() -> io::Result<()> {
    let null = std::fs::File::options().write(true).open("/dev/null")?;
    rustix::stdio::dup2_stdout(&null)?;
    Ok(())
}

fn serve_x11(offer: &Offer) -> Result<(), Box<dyn Error>> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id()?;
    conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &CreateWindowAux::new())?;
    let atom = |name: &str| -> Result<u32, Box<dyn Error>> { Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    let clipboard = atom("CLIPBOARD")?;
    let targets = atom("TARGETS")?;
    let formats = offer
        .iter()
        .map(|(mime, data)| Ok((atom(mime)?, data)))
        .collect::<Result<Vec<_>, Box<dyn Error>>>()?;

    conn.set_selection_owner(window, clipboard, x11rb::CURRENT_TIME)?;
    if conn.get_selection_owner(clipboard)?.reply()?.owner != window {
        return Err("another program holds the clipboard".into());
    }
    close_stdout()?;
    loop {
        match conn.wait_for_event()? {
            Event::SelectionRequest(r) => {
                let property = if r.property == x11rb::NONE { r.target } else { r.property };
                let found = formats.iter().find(|(atom, _)| *atom == r.target);
                if r.target == targets {
                    let all: Vec<u32> = [targets].into_iter().chain(formats.iter().map(|f| f.0)).collect();
                    conn.change_property32(PropMode::REPLACE, r.requestor, property, AtomEnum::ATOM, &all)?;
                } else if let Some((_, data)) = found {
                    conn.change_property8(PropMode::REPLACE, r.requestor, property, r.target, data.as_bytes())?;
                }
                let answer = SelectionNotifyEvent {
                    response_type: SELECTION_NOTIFY_EVENT,
                    sequence: 0,
                    time: r.time,
                    requestor: r.requestor,
                    selection: r.selection,
                    target: r.target,
                    property: if r.target == targets || found.is_some() { property } else { x11rb::NONE },
                };
                conn.send_event(false, r.requestor, EventMask::NO_EVENT, answer)?;
                conn.flush()?;
            }
            Event::SelectionClear(_) => return Ok(()),
            _ => {}
        }
    }
}

/// The files on the clipboard, and whether they were cut. Blocks.
pub fn copied_files() -> Result<(Vec<PathBuf>, bool), String> {
    let read = |mime: &str| read(mime).map_err(|e| format!("Can't read the clipboard: {e}"));
    let found = match read("x-special/gnome-copied-files")? {
        Some(list) => parse_gnome(&list),
        None => {
            let list = read("text/uri-list")?.unwrap_or_default();
            let cut = read("application/x-kde-cutselection")?.is_some_and(|c| c.starts_with('1'));
            (parse_uris(&list), cut)
        }
    };
    if found.0.is_empty() {
        return Err("There are no files to paste".into());
    }
    Ok(found)
}

fn parse_gnome(list: &str) -> (Vec<PathBuf>, bool) {
    let (what, uris) = list.split_once('\n').unwrap_or_default();
    (parse_uris(uris), what.trim() == "cut")
}

fn parse_uris(list: &str) -> Vec<PathBuf> {
    let uris = list.lines().filter(|l| !l.starts_with('#'));
    uris.filter_map(|l| Url::parse(l.trim()).ok()?.to_file_path().ok()).collect()
}

/// None if the clipboard has nothing in this format.
fn read(mime: &str) -> Result<Option<String>, Box<dyn Error>> {
    use paste::Error::{ClipboardEmpty, NoMimeType, NoSeats};
    match paste::get_contents(paste::ClipboardType::Regular, paste::Seat::Unspecified, paste::MimeType::Specific(mime)) {
        Ok((mut pipe, _)) => {
            let mut data = Vec::new();
            pipe.read_to_end(&mut data)?;
            Ok(Some(String::from_utf8_lossy(&data).into_owned()))
        }
        Err(NoSeats | ClipboardEmpty | NoMimeType) => Ok(None),
        // as in `try_serve`
        Err(_) => read_x11(mime),
    }
}

fn read_x11(mime: &str) -> Result<Option<String>, Box<dyn Error>> {
    let (conn, screen) = x11rb::connect(None)?;
    let root = conn.setup().roots[screen].root;
    let window = conn.generate_id()?;
    let events = CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE);
    conn.create_window(0, window, root, 0, 0, 1, 1, 0, WindowClass::INPUT_ONLY, 0, &events)?;
    let atom = |name: &str| -> Result<u32, Box<dyn Error>> { Ok(conn.intern_atom(false, name.as_bytes())?.reply()?.atom) };
    let (property, in_parts) = (atom("GRACKLE_PASTE")?, atom("INCR")?);
    conn.convert_selection(window, atom("CLIPBOARD")?, atom(mime)?, property, x11rb::CURRENT_TIME)?;
    conn.flush()?;

    let mut until = Instant::now() + X11_WAIT;
    let mut parts: Option<Vec<u8>> = None;
    loop {
        let Some(event) = conn.poll_for_event()? else {
            if Instant::now() > until {
                return Err("the program that has the files doesn't answer".into());
            }
            std::thread::sleep(Duration::from_millis(5));
            continue;
        };
        let take = || conn.get_property(true, window, property, AtomEnum::ANY, 0, u32::MAX / 4);
        match event {
            Event::SelectionNotify(e) if e.property == x11rb::NONE => return Ok(None),
            Event::SelectionNotify(_) => {
                let got = take()?.reply()?;
                if got.type_ != in_parts {
                    return Ok(Some(String::from_utf8_lossy(&got.value).into_owned()));
                }
                parts = Some(Vec::new()); // reading it asked for the first one
            }
            Event::PropertyNotify(e) if e.atom == property && e.state == Property::NEW_VALUE => {
                let Some(all) = &mut parts else { continue };
                let got = take()?.reply()?;
                if got.value.is_empty() {
                    return Ok(Some(String::from_utf8_lossy(all).into_owned()));
                }
                all.extend(got.value);
                until = Instant::now() + X11_WAIT;
            }
            _ => {}
        }
    }
}

const X11_WAIT: Duration = Duration::from_secs(3);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_from_other_programs() {
        let paths = ["/d/år 1%.txt", "/d/b"].map(PathBuf::from);
        for cut in [false, true] {
            let offer = files(&paths, cut).unwrap();
            assert_eq!(parse_gnome(&offer[1].1), (paths.to_vec(), cut));
        }
        assert_eq!(parse_uris("# a comment\r\nfile:///d/b\r\nhttps://example.org/x\r\n"), paths[1..]);
        assert_eq!(parse_gnome("copy"), (vec![], false));
    }

    #[test]
    fn file_formats() {
        let get = |offer: &Offer, mime: &str| offer.iter().find(|(m, _)| m == mime).map(|(_, d)| d.clone());
        let paths = ["/d/år 1%.txt", "/d/b"].map(PathBuf::from);
        let copy = files(&paths[..1], false).unwrap();
        assert_eq!(get(&copy, "text/uri-list").unwrap(), "file:///d/%C3%A5r%201%25.txt\r\n");
        assert_eq!(get(&copy, "x-special/gnome-copied-files").unwrap(), "copy\nfile:///d/%C3%A5r%201%25.txt");
        assert_eq!(get(&copy, "text/plain").unwrap(), "/d/år 1%.txt");
        assert_eq!(get(&copy, "application/x-kde-cutselection"), None);
        let cut = files(&paths, true).unwrap();
        assert_eq!(
            get(&cut, "x-special/gnome-copied-files").unwrap(),
            "cut\nfile:///d/%C3%A5r%201%25.txt\nfile:///d/b"
        );
        assert_eq!(get(&cut, "text/uri-list").unwrap(), "file:///d/%C3%A5r%201%25.txt\r\nfile:///d/b\r\n");
        assert_eq!(get(&cut, "application/x-kde-cutselection").unwrap(), "1");
    }
}
