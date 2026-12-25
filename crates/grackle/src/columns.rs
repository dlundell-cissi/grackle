//! The columns of the results: which there are, which are shown, and what the daemon can't tell about
//! a file.

use crate::shares;
use crate::theme::Sizes;
use grackle_index::Sort;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

/// In the order in which they are shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Column {
    Name,
    Path,
    Extension,
    Type,
    Size,
    Modified,
    Created,
    Accessed,
}

impl Column {
    pub const ALL: [Column; 8] = [
        Column::Name,
        Column::Path,
        Column::Extension,
        Column::Type,
        Column::Size,
        Column::Modified,
        Column::Created,
        Column::Accessed,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Column::Name => "Name",
            Column::Path => "Path",
            Column::Extension => "Extension",
            Column::Type => "Type",
            Column::Size => "Size",
            Column::Modified => "Date Modified",
            Column::Created => "Date Created",
            Column::Accessed => "Date Accessed",
        }
    }

    /// Its name in the state file.
    pub fn key(self) -> &'static str {
        match self {
            Column::Name => "name",
            Column::Path => "path",
            Column::Extension => "extension",
            Column::Type => "type",
            Column::Size => "size",
            Column::Modified => "modified",
            Column::Created => "created",
            Column::Accessed => "accessed",
        }
    }

    /// How the daemon sorts by it. It has no order for the last two, and sorting only the rows that
    /// are loaded would be wrong.
    pub fn sort(self) -> Option<Sort> {
        Some(match self {
            Column::Name => Sort::Name,
            Column::Path => Sort::Path,
            // the type is named after the extension
            Column::Extension | Column::Type => Sort::Ext,
            Column::Size => Sort::Size,
            Column::Modified => Sort::Mtime,
            Column::Created | Column::Accessed => return None,
        })
    }

    /// Whether the first click on it sorts downwards: biggest and newest first is what one looks for.
    pub fn descends(self) -> bool {
        matches!(self, Column::Size | Column::Modified)
    }

    /// None for the two that share what the others leave.
    fn width(self) -> Option<f32> {
        match self {
            Column::Name | Column::Path => None,
            Column::Extension => Some(100.),
            Column::Type => Some(130.),
            Column::Size => Some(120.),
            Column::Modified | Column::Created | Column::Accessed => Some(150.),
        }
    }
}

/// No column gets narrower.
pub const MIN_WIDTH: f32 = 40.;
/// Name and Path only get narrower than this if the user makes them so.
const MIN_SHARE: f32 = 100.;

/// The widths that the user chose. A column without one gets what fits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Widths([Option<f32>; Column::ALL.len()]);

impl Widths {
    pub fn get(&self, column: Column) -> Option<f32> {
        self.0[column as usize]
    }

    pub fn set(&mut self, column: Column, width: Option<f32>) {
        self.0[column as usize] = width;
    }

    /// The widths of `columns` in a window that has `room` for them. Only which columns are shown
    /// decides them, never what is in them.
    pub fn fit(&self, columns: &[Column], room: f32, sizes: Sizes) -> Vec<f32> {
        let usual = |c: &Column| c.width().map(|w| sizes.wide(w));
        let free = columns.iter().filter(|c| self.get(**c).is_none());
        let shares = free.clone().filter(|c| c.width().is_none()).count() as f32;
        let others: f32 = free.filter_map(usual).sum();
        let left = room - columns.iter().filter_map(|c| self.get(*c)).sum::<f32>();
        // when it gets too little for all, the others shrink
        let scale = if others > 0. {
            ((left - shares * MIN_SHARE) / others).clamp(0.4, 1.)
        } else {
            1.
        };
        let share = ((left - others * scale) / shares.max(1.)).max(MIN_SHARE);
        let width = |c: &Column| self.get(*c).or(usual(c).map(|w| w * scale)).unwrap_or(share);
        columns.iter().map(width).collect()
    }
}

/// The columns that are shown. Name always is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Columns([bool; Column::ALL.len()]);

impl Default for Columns {
    fn default() -> Self {
        Columns::from_iter([Column::Path, Column::Size, Column::Modified])
    }
}

impl FromIterator<Column> for Columns {
    fn from_iter<T: IntoIterator<Item = Column>>(columns: T) -> Self {
        let mut shown = Columns(Column::ALL.map(|c| c == Column::Name));
        for column in columns {
            shown.set(column, true);
        }
        shown
    }
}

impl Columns {
    pub fn has(&self, column: Column) -> bool {
        self.0[column as usize]
    }

    pub fn set(&mut self, column: Column, shown: bool) {
        self.0[column as usize] = shown || column == Column::Name;
    }

    pub fn iter(self) -> impl Iterator<Item = Column> {
        Column::ALL.into_iter().filter(move |c| self.has(*c))
    }
}

/// The dates that the daemon doesn't send, in Unix seconds. 0 is unknown: not every file system knows
/// when a file was created.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Dates {
    pub created: i64,
    pub accessed: i64,
}

impl Dates {
    /// Asks the disk, which can take long on a network share. Of a link it is the link's own dates,
    /// unless it leads to a folder, as the daemon does it too.
    pub fn read(path: &Path) -> Dates {
        // where a link leads to a share that doesn't answer, the other rows would wait for it
        let folder = (!shares::is_remote(path)).then(|| path.metadata().ok()).flatten().filter(|m| m.is_dir());
        let Some(meta) = folder.or_else(|| path.symlink_metadata().ok()) else {
            return Dates::default();
        };
        let seconds = |time: std::io::Result<SystemTime>| match time.map(|t| t.duration_since(UNIX_EPOCH)) {
            Ok(Ok(after)) => after.as_secs() as i64,
            Ok(Err(before)) => -(before.duration().as_secs_f64().ceil() as i64),
            Err(_) => 0,
        };
        Dates {
            created: seconds(meta.created()),
            accessed: seconds(meta.accessed()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn name_stays() {
        let mut columns = Columns::default();
        columns.set(Column::Name, false);
        columns.set(Column::Path, false);
        columns.set(Column::Accessed, true);
        assert_eq!(
            columns.iter().collect::<Vec<_>>(),
            [Column::Name, Column::Size, Column::Modified, Column::Accessed]
        );
        assert_eq!(Columns::from_iter([]).iter().collect::<Vec<_>>(), [Column::Name]);
        assert!(Column::ALL.iter().enumerate().all(|(i, c)| *c as usize == i));
    }

    #[test]
    fn widths() {
        use Column::*;
        let normal = Sizes { text: 14. };
        let mut own = Widths::default();
        let columns = [Name, Path, Size, Modified];
        assert_eq!(own.fit(&columns, 870., normal), [300., 300., 120., 150.]);
        assert_eq!(own.fit(&columns, 335., normal), [100., 100., 60., 75.]);
        assert_eq!(own.fit(&columns, 10., normal), [100., 100., 48., 60.], "the window scrolls sideways");
        assert_eq!(own.fit(&columns, 1140., Sizes { text: 28. }), [300., 300., 240., 300.]);
        own.set(Name, Some(500.));
        assert_eq!(own.fit(&columns, 870., normal), [500., 100., 120., 150.]);
        own.set(Path, Some(50.));
        assert_eq!(own.fit(&columns, 1000., normal), [500., 50., 120., 150.], "nothing fills the window");
        assert_eq!(own.fit(&[Name], 1000., normal), [500.]);
    }

    #[test]
    fn dates_of_a_file() {
        let path = std::env::temp_dir().join(format!("grackle-dates-{}", std::process::id()));
        let file = std::fs::File::create(&path).unwrap();
        for (accessed, seconds) in [
            (UNIX_EPOCH + std::time::Duration::from_secs(1000), 1000),
            (UNIX_EPOCH - std::time::Duration::from_secs(5), -5),
        ] {
            file.set_times(std::fs::FileTimes::new().set_accessed(accessed)).unwrap();
            assert_eq!(Dates::read(&path).accessed, seconds);
        }
        let link = path.with_extension("link");
        std::os::unix::fs::symlink(&path, &link).unwrap();
        assert_ne!(Dates::read(&link).accessed, -5, "a link to a file");
        std::fs::remove_file(&path).unwrap();
        std::fs::create_dir(&path).unwrap();
        let at = UNIX_EPOCH + std::time::Duration::from_secs(1000);
        let folder = std::fs::File::open(&path).unwrap();
        folder.set_times(std::fs::FileTimes::new().set_accessed(at)).unwrap();
        assert_eq!(Dates::read(&link).accessed, 1000, "a link to a folder");
        std::fs::remove_dir(&path).unwrap();
        std::fs::remove_file(&link).unwrap();
        assert_eq!(Dates::read(&path), Dates::default());
    }
}
