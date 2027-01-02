//! Which settings are in the menu's grid. The Edit button takes them out and puts them back.

use std::{fs, io, path::PathBuf};

use bluecosm_core::config;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cell {
    Wifi,
    Bluetooth,
    Keyboard,
    Microphone,
    Quiet,
    DarkMode,
    Airplane,
    Screenshot,
}

impl Cell {
    pub const ALL: [Self; 8] = [
        Self::Wifi,
        Self::Bluetooth,
        Self::Quiet,
        Self::DarkMode,
        Self::Microphone,
        Self::Keyboard,
        Self::Airplane,
        Self::Screenshot,
    ];

    pub const fn is_connectivity(self) -> bool {
        matches!(self, Self::Wifi | Self::Bluetooth)
    }

    pub fn label(self) -> String {
        match self {
            Self::Wifi => crate::fl!("common-quick-wifi"),
            Self::Bluetooth => crate::fl!("common-quick-bluetooth"),
            Self::Keyboard => crate::fl!("common-quick-keyboard-light"),
            Self::Microphone => crate::fl!("common-quick-microphone"),
            Self::Quiet => crate::fl!("common-quick-dnd"),
            Self::DarkMode => crate::fl!("common-quick-dark-mode"),
            Self::Airplane => crate::fl!("common-quick-airplane"),
            Self::Screenshot => crate::fl!("common-quick-screenshot"),
        }
    }

    /// Its name in the file, which stays the same when the label changes
    fn id(self) -> &'static str {
        match self {
            Self::Wifi => "wifi",
            Self::Bluetooth => "bluetooth",
            Self::Keyboard => "keyboard",
            Self::Microphone => "microphone",
            Self::Quiet => "quiet",
            Self::DarkMode => "dark-mode",
            Self::Airplane => "airplane",
            Self::Screenshot => "screenshot",
        }
    }
}

/// The settings that are not in the grid
#[derive(Debug, Clone, PartialEq)]
pub struct Hidden(Vec<Cell>);

impl Default for Hidden {
    fn default() -> Self {
        Self(vec![Cell::Airplane, Cell::Screenshot])
    }
}

impl Hidden {
    pub fn read() -> Self {
        fs::read_to_string(file()).map_or_else(|_| Self::default(), |ids| Self::parse(&ids))
    }

    fn parse(ids: &str) -> Self {
        let find = |id: &str| Cell::ALL.into_iter().find(|cell| cell.id() == id.trim());
        Self(ids.lines().filter_map(find).collect())
    }

    fn print(&self) -> String {
        self.0
            .iter()
            .map(|cell| format!("{}\n", cell.id()))
            .collect()
    }

    pub fn contains(&self, cell: Cell) -> bool {
        self.0.contains(&cell)
    }

    /// Takes the setting out of the grid, or puts it back.
    pub fn toggle(&mut self, cell: Cell) {
        if self.contains(cell) {
            self.0.retain(|hidden| *hidden != cell);
        } else {
            self.0.push(cell);
        }
    }

    pub fn write(&self) -> io::Result<()> {
        config::write_whole(file(), &self.print())
    }
}

fn file() -> PathBuf {
    config::user_folder().join("bluecosm/quick-settings-hidden")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remembers_what_is_hidden() {
        let mut hidden = Hidden::default();
        hidden.toggle(Cell::Airplane);
        hidden.toggle(Cell::Quiet);
        assert_eq!(hidden.print(), "screenshot\nquiet\n");
        assert_eq!(Hidden::parse(&hidden.print()), hidden);
        assert_eq!(Hidden::parse("something new\nquiet\n").0, [Cell::Quiet]);
        assert_eq!(Hidden::parse("").0, []);
    }
}
