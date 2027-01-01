//! What an extraction did with every file, as a table beside the files: `Journal.row` of app/anno_rda_extract.py.
use std::collections::BTreeSet;
use std::fmt::Write;
use std::fs;
use std::path::Path;

use crate::archive::Live;

pub const NAME: &str = "_manifest.tsv";
const TITLES: &str = "action\tarchive\tpath\tsize\tmtime\n";

pub(super) struct Record(String);

impl Record {
    pub fn new() -> Self {
        Self(TITLES.into())
    }

    fn row(&mut self, action: &str, archive: &str, name: &str, bytes: u64, time: u64) {
        // Into a String it always works.
        let _ = writeln!(self.0, "{action}\t{archive}\t{name}\t{bytes}\t{time}");
    }

    pub fn tells(&mut self, action: &str, file: &Live) {
        let own = file.entry;
        // Of what failed only the bytes in the archive are sure.
        let bytes = if action == "fail" { own.stored } else { own.size };
        self.row(action, &file.archive.name, &own.name, bytes, own.time);
    }

    pub fn deletes(&mut self, archive: &str, name: &str) {
        self.row("delete", archive, name, 0, 0);
    }

    pub fn saves(&self, folder: &Path) -> Result<(), String> {
        let path = folder.join(NAME);
        fs::write(&path, &self.0).map_err(|why| format!("{}: {why}", path.display()))
    }
}

/// The files, in lower case, that the extraction into *folder* wrote or found there, by the table that it left.
pub fn made(folder: &Path) -> Result<BTreeSet<String>, String> {
    let path = folder.join(NAME);
    let text = fs::read_to_string(&path).map_err(|why| format!("{}: {why}", path.display()))?;
    let all = listed(&text);
    if all.is_empty() { Err(format!("{}: it lists no files", path.display())) } else { Ok(all) }
}

/// Of a file that has several rows the last one counts.
fn listed(text: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for line in text.lines().skip(1) {
        let mut parts = line.split('\t');
        let (Some(action), Some(name)) = (parts.next(), parts.nth(1)) else { continue };
        match action {
            "write" | "skip" | "plan" => _ = found.insert(name.to_lowercase()),
            "delete" | "would-delete" => _ = found.remove(&name.to_lowercase()),
            _ => {}
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_has_the_five_columns_of_the_titles() {
        let mut own = Record::new();
        own.deletes("data5.rda", "data/a.cfg");
        let rows: Vec<Vec<&str>> = own.0.lines().map(|own| own.split('\t').collect()).collect();
        assert_eq!(rows[1], ["delete", "data5.rda", "data/a.cfg", "0", "0"]);
        assert_eq!(rows[0].len(), rows[1].len());
    }

    #[test]
    fn the_last_row_of_a_file_counts() {
        let mut own = Record::new();
        own.row("write", "a.rda", "data/A.cfg", 4, 0);
        own.row("write", "a.rda", "data/b.cfg", 4, 0);
        own.row("fail", "a.rda", "data/c.cfg", 4, 0);
        own.deletes("b.rda", "data/B.cfg");
        assert_eq!(listed(&own.0), BTreeSet::from(["data/a.cfg".to_string()]));
    }
}
