//! The columns of the results: which there are, which are shown, and what the daemon can't tell about
//! a file.

use gpui::{Div, prelude::*, px};
use kestrel_index::Sort;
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

    /// Gives `d` the width of this column, the same in the header, the rows and the background. Only
    /// the columns that are shown decide the widths, never what is in them.
    pub fn sized(self, d: Div) -> Div {
        let d = d.px(px(8.)).overflow_hidden().whitespace_nowrap();
        let width = match self {
            // these two share what is left. When that gets too little, the others shrink
            Column::Name | Column::Path => return d.flex_1().min_w(px(100.)),
            Column::Extension => 100.,
            Column::Type => 130.,
            Column::Size => 120.,
            Column::Modified | Column::Created | Column::Accessed => 150.,
        };
        d.flex_grow_0().flex_shrink_1().flex_basis(px(width)).min_w_0()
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
    /// Asks the disk, which can take long on a network share. Of a link it is the link's own dates, as
    /// the daemon does it too.
    pub fn read(path: &Path) -> Dates {
        let Ok(meta) = path.symlink_metadata() else { return Dates::default() };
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
        std::fs::remove_file(&path).unwrap();
        assert_eq!(Dates::read(&path), Dates::default());
    }
}
