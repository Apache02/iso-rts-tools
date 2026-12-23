//! Reads INI files in the lenient way the original game does.
//!
//! Bytes are Latin-1. `;` starts a comment anywhere on a line. Lines that are neither
//! `[section]` nor `key=value` are skipped, so parsing never fails. A repeated section
//! continues the earlier one; a repeated key keeps its place and takes the last value.

use std::collections::HashMap;

const COMMENT: char = ';';

/// A parsed INI file: its sections in file order.
#[derive(Debug, Clone, Default)]
pub struct Ini {
    sections: Vec<Section>,
    /// Where each section is in `sections`: the game's rules have thousands.
    by_name: HashMap<String, usize>,
}

/// One section: its name and its entries in file order.
#[derive(Debug, Clone)]
pub struct Section {
    pub name: String,
    entries: Vec<(String, String)>,
    /// Where each key is in `entries`: the packed sections of maps have thousands.
    by_key: HashMap<String, usize>,
}

impl Ini {
    /// Parses INI bytes.
    pub fn parse(bytes: &[u8]) -> Ini {
        let text: String = bytes.iter().map(|&b| char::from(b)).collect();
        let mut ini = Ini::default();
        let mut current: Option<usize> = None;
        for raw in text.lines() {
            let line = raw.split(COMMENT).next().unwrap_or("").trim();
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                current = Some(ini.section_index(name.trim()));
            } else if let (Some(index), Some((key, value))) = (current, line.split_once('=')) {
                let key = key.trim();
                if !key.is_empty() {
                    ini.sections[index].set(key, value.trim());
                }
            }
        }
        ini
    }

    /// The section with this name, if the file has it.
    pub fn section(&self, name: &str) -> Option<&Section> {
        Some(&self.sections[*self.by_name.get(name)?])
    }

    /// All sections in file order.
    pub fn sections(&self) -> impl Iterator<Item = &Section> {
        self.sections.iter()
    }

    /// Lays another file over this one, key by key: its values replace those of the same section
    /// and key, and its other keys and sections are added at the end.
    pub fn overlay(&mut self, over: &Ini) {
        for section in &over.sections {
            let index = self.section_index(&section.name);
            for (key, value) in section.entries() {
                self.sections[index].set(key, value);
            }
        }
    }

    fn section_index(&mut self, name: &str) -> usize {
        if let Some(&index) = self.by_name.get(name) {
            return index;
        }
        let index = self.sections.len();
        self.sections.push(Section {
            name: name.to_string(),
            entries: Vec::new(),
            by_key: HashMap::new(),
        });
        self.by_name.insert(name.to_string(), index);
        index
    }
}

impl Section {
    /// The value of a key, if the section has it.
    pub fn get(&self, key: &str) -> Option<&str> {
        Some(self.entries[*self.by_key.get(key)?].1.as_str())
    }

    /// All entries in file order.
    pub fn entries(&self) -> impl Iterator<Item = (&str, &str)> {
        self.entries.iter().map(|(k, v)| (k.as_str(), v.as_str()))
    }

    fn set(&mut self, key: &str, value: &str) {
        if let Some(&index) = self.by_key.get(key) {
            self.entries[index].1 = value.to_string();
        } else {
            self.by_key.insert(key.to_string(), self.entries.len());
            self.entries.push((key.to_string(), value.to_string()));
        }
    }
}
