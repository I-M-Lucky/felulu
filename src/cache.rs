//! Work that is remembered, so redraws do not repeat it.
use crate::{fs_ops, grouped_entries, views, App, GroupBy};
use std::{fs, path::PathBuf, rc::Rc, time::SystemTime};

#[derive(Default)]
pub struct Layout {
    key: (u64, usize, u8, String, bool),
    pub groups: Vec<(String, Vec<usize>)>,
    /// Gallery rows: a month heading, or up to three pictures.
    pub months: Vec<(Option<String>, Vec<usize>)>,
}

pub struct Selected {
    gen: u64,
    paths: Vec<PathBuf>,
    pub first: fs_ops::Entry,
    pub readonly: bool,
    pub bytes: u64,
}

impl App {
    /// Filtered, grouped rows, rebuilt only when something changes.
    pub(crate) fn layout(&mut self, query: &str) -> Rc<Layout> {
        let key = (self.gen, self.items.len(), self.group_by as u8, query.to_string(), self.hidden);
        if self.layout.key == key {
            return self.layout.clone();
        }
        let shown: Vec<usize> = (0..self.items.len())
            .filter(|&i| self.hidden || !self.items[i].hidden)
            .filter(|&i| query.is_empty() || self.items[i].path.to_string_lossy().to_lowercase().contains(query))
            .collect();
        let mut months: Vec<(Option<String>, Vec<usize>)> = vec![];
        let mut groups = vec![];
        if self.tabs[self.tab].gallery {
            const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
            let mut last = (0, 0);
            for &i in &shown {
                let (y, m, ..) = views::local(self.items[i].time.unwrap_or(SystemTime::UNIX_EPOCH));
                if (y, m) != last {
                    last = (y, m);
                    months.push((Some(format!("{} {y}", MONTHS[m as usize - 1])), vec![]));
                }
                match months.last_mut() {
                    Some((None, row)) if row.len() < 3 => row.push(i),
                    _ => months.push((None, vec![i])),
                }
            }
        } else {
            let group: GroupBy = self.group_by;
            groups = grouped_entries(&self.items, &shown, group, views::local(SystemTime::now()));
        }
        self.layout = Rc::new(Layout { key, groups, months });
        self.layout.clone()
    }

    /// Details of the selection, read from disk once.
    pub(crate) fn selected(&mut self) -> Option<Rc<Selected>> {
        let first = self.sel.first()?;
        if self.selected.as_ref().is_none_or(|s| s.gen != self.gen || s.paths != self.sel) {
            let bytes = self.sel.iter().filter_map(|p| fs::metadata(p).ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
            self.selected = Some(Rc::new(Selected {
                gen: self.gen,
                paths: self.sel.clone(),
                readonly: fs::metadata(first).is_ok_and(|m| m.permissions().readonly()),
                first: fs_ops::entry(first.clone()),
                bytes,
            }));
        }
        self.selected.clone()
    }
}

/// Where the last Gallery scan is kept.
pub fn gallery_file() -> PathBuf {
    std::env::var_os("LOCALAPPDATA").map_or_else(std::env::temp_dir, PathBuf::from).join("felulu-gallery.txt")
}
