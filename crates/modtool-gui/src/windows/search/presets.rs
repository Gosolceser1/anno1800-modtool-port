//! The searches of `filter_all.txt`: name, XML path and type of the value.

use std::collections::HashSet;
use std::fs;
use std::path::Path;

const DEFAULT_CHOICE_FILTER: &str = "_lPopulation;_tFarmsAll;_tFactoriesAll;_iItemsAll;_tPublicAll;_pProductsAll;_sShipsAll;_lFertilityAll;_tFarmFieldsAll;_tBuffFactory";

/// One `Display name;XML path;type` entry of `filter_all.txt`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterProperty {
    /// Display name (`$USED[$C]`, translated with `GT` in `$CBPROPERTY`).
    pub name: String,
    /// XML path relative to `Values//` (`$USEDXML[$C]`, `$IVALUEXML`).
    pub xml_path: String,
    /// Property type (`$USEDTYPE[$C]`): `text`, `int`, `bool`, `guid`,
    /// `guid_product`, `guid_Fertility`, `guid_PopulationLevel7`, …
    pub kind: String,
}

/// Writable preset file (`filter_all.txt` copy) and its `FILTERXML_FILLCOMBO`
/// / preset-menu operations.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterPresets {
    /// Raw lines without line terminators.
    pub lines: Vec<String>,
}

/// `$CMDSTRING` for a display mode (70715–70731): `;Product`, `;Farm`,
/// `;Factory`, `;Item`, `;Vehicle`, `;Public`, or `*` for mode 7 ("All").
pub fn mode_command(display_mode: i32) -> &'static str {
    match display_mode {
        1 => ";Product",
        2 => ";Farm",
        3 => ";Factory",
        4 => ";Item",
        5 => ";Vehicle",
        6 => ";Public",
        _ => "*",
    }
}

impl FilterPresets {
    /// Parse file text into lines (`\r\n` / `\n` aware).
    pub fn from_text(text: &str) -> Self {
        Self {
            lines: text
                .lines()
                .map(|line| line.trim_end_matches('\r').to_owned())
                .collect(),
        }
    }

    /// Read a preset file.
    pub fn load(path: &Path) -> Result<Self, String> {
        let text = modtool_core::autoit::read_text(path)
            .map_err(|error| format!("cannot read {}: {error}", path.display()))?;
        Ok(Self::from_text(&text))
    }

    /// Write the preset file with CRLF line endings (`FileWriteLine`).
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent()
            && !parent.as_os_str().is_empty()
        {
            fs::create_dir_all(parent)
                .map_err(|error| format!("cannot create {}: {error}", parent.display()))?;
        }
        let mut text = self.lines.join("\r\n");
        if !text.is_empty() {
            text.push_str("\r\n");
        }
        fs::write(path, text).map_err(|error| format!("cannot write {}: {error}", path.display()))
    }

    /// Raw lines collected for `display_mode` (`FILTERXML_FILLCOMBO`
    /// 70732–70757): the lines after the `$CMDSTRING` header up to the next
    /// `;` line, or for `*` every non-`;` line deduplicated in file order.
    fn raw_lines_for(&self, display_mode: i32) -> Vec<String> {
        let command = mode_command(display_mode);
        let mut collected = Vec::new();
        if command != "*" {
            let Some(header) = self.lines.iter().position(|line| line == command) else {
                return collected;
            };
            for line in self.lines.iter().skip(header + 1) {
                if line.starts_with(';') {
                    break;
                }
                collected.push(line.clone());
            }
        } else {
            for line in &self.lines {
                if line.starts_with(';') || line.is_empty() {
                    continue;
                }
                if !collected.contains(line) {
                    collected.push(line.clone());
                }
            }
        }
        collected
    }

    /// `FILTERXML_FILLCOMBO` entry list for a display mode: valid
    /// `name;xml;type` lines in file order (`$USED`/`$USEDXML`/`$USEDTYPE`
    /// after 70758–70767).
    pub fn entries_for(&self, display_mode: i32) -> Vec<FilterProperty> {
        let mut entries = Vec::new();
        for line in self.raw_lines_for(display_mode) {
            let parts: Vec<&str> = line.split(';').collect();
            if parts.len() > 2 {
                entries.push(FilterProperty {
                    name: parts[0].to_owned(),
                    xml_path: parts[1].to_owned(),
                    kind: parts[2].to_owned(),
                });
            }
        }
        entries
    }

    /// Existing entries matching `predicate` within the scope of `command`
    /// (`*` = whole file).
    fn scope_indices(&self, command: &str) -> Vec<usize> {
        if command == "*" {
            return (0..self.lines.len())
                .filter(|&index| {
                    let line = &self.lines[index];
                    !line.starts_with(';') && !line.is_empty()
                })
                .collect();
        }
        let Some(header) = self.lines.iter().position(|line| line == command) else {
            return Vec::new();
        };
        let mut indices = Vec::new();
        for index in header + 1..self.lines.len() {
            if self.lines[index].starts_with(';') {
                break;
            }
            if !self.lines[index].is_empty() {
                indices.push(index);
            }
        }
        indices
    }

    /// `$M_DEFFLTSAVE` (71217–71278): replace the entry with the same XML path
    /// inside the `command` scope, or insert `name;xml;kind` at the top of the
    /// section (after the header; after the first file line for `*`).
    /// Returns `true` when an existing entry was replaced.
    pub fn save_preset(&mut self, command: &str, xml_path: &str, name: &str, kind: &str) -> bool {
        let needle = format!(";{xml_path};");
        let line = format!("{name};{xml_path};{}", kind.to_lowercase());
        for index in self.scope_indices(command) {
            if self.lines[index].contains(&needle) {
                self.lines[index] = line;
                return true;
            }
        }
        let insert_at = if command == "*" {
            1.min(self.lines.len())
        } else {
            match self.lines.iter().position(|existing| existing == command) {
                Some(header) => header + 1,
                None => self.lines.len(),
            }
        };
        self.lines.insert(insert_at, line);
        false
    }

    /// `$M_DEFFLTDELETE` (71182–71216): remove every entry with `xml_path`
    /// inside the `command` scope. Returns the number of removed lines.
    pub fn delete_preset(&mut self, command: &str, xml_path: &str) -> usize {
        let needle = format!(";{xml_path};");
        let remove: HashSet<usize> = self
            .scope_indices(command)
            .into_iter()
            .filter(|&index| self.lines[index].contains(&needle))
            .collect();
        if remove.is_empty() {
            return 0;
        }
        let before = self.lines.len();
        let mut index = 0usize;
        self.lines.retain(|_| {
            let keep = !remove.contains(&index);
            index += 1;
            keep
        });
        before - self.lines.len()
    }
}

/// `FILTERXML_GETCHOICEARR($CTRLTYPE)` (70777–70797): returns the `QUICKLOAD`
/// filter string for a property type (`guid_product`, `guid_Fertility`,
/// `guid_PopulationLevel7`, `guid_target`, …).
pub fn objects_of_type(ctrl_type: &str) -> &'static str {
    let mut parts = ctrl_type.split('_');
    let first = parts.next().unwrap_or("");
    if first.eq_ignore_ascii_case("guid")
        && let Some(second) = parts.next()
    {
        match second.to_ascii_lowercase().as_str() {
            "product" => return "#_pProducts",
            "populationlevel7" => return "_pProductsWorkforce",
            "fertility" => return "#_lFertility",
            "target" => return "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lEffects",
            _ => {}
        }
    }
    DEFAULT_CHOICE_FILTER
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_commands_and_choice_arrays_follow_source() {
        assert_eq!(mode_command(7), "*");
        assert_eq!(mode_command(1), ";Product");
        assert_eq!(mode_command(2), ";Farm");
        assert_eq!(mode_command(3), ";Factory");
        assert_eq!(mode_command(4), ";Item");
        assert_eq!(mode_command(5), ";Vehicle");
        assert_eq!(mode_command(6), ";Public");
        assert_eq!(objects_of_type("text"), DEFAULT_CHOICE_FILTER);
        assert_eq!(objects_of_type("guid"), DEFAULT_CHOICE_FILTER);
        assert_eq!(objects_of_type("guid_product"), "#_pProducts");
        assert_eq!(objects_of_type("guid_Product"), "#_pProducts");
        assert_eq!(
            objects_of_type("guid_PopulationLevel7"),
            "_pProductsWorkforce"
        );
        assert_eq!(objects_of_type("guid_fertility"), "#_lFertility");
        assert_eq!(
            objects_of_type("guid_target"),
            "_tFarmsAll;_tFactoriesAll;_tPublicAll;_lEffects"
        );
        assert_eq!(objects_of_type("guid_ship"), DEFAULT_CHOICE_FILTER);
    }

    #[test]
    fn presets_parse_sections_and_used_entries() {
        let presets = FilterPresets::from_text(
            ";Product\nAlpha;Alpha/Path;text\nBeta;Beta//Path;int\n\n;Vehicle\nAlpha;Alpha/Path;text\nGamma;Gamma;bool\n;Item\nG;G/*/P;guid_product\n",
        );
        let all = presets.entries_for(7);
        // `*`: every non-`;` line, deduplicated in file order.
        assert_eq!(
            all.iter().map(|e| e.name.as_str()).collect::<Vec<_>>(),
            vec!["Alpha", "Beta", "Gamma", "G"]
        );
        let product = presets.entries_for(1);
        assert_eq!(product.len(), 2);
        assert_eq!(product[0].xml_path, "Alpha/Path");
        assert_eq!(product[1].kind, "int");
        let vehicle = presets.entries_for(5);
        assert_eq!(vehicle.len(), 2);
        assert_eq!(vehicle[1].name, "Gamma");
        assert!(presets.entries_for(6).is_empty(), "no ;Public section");
    }

    #[test]
    fn presets_save_replace_insert_and_delete() {
        let mut presets = FilterPresets::from_text(
            ";Product\nA;A/Path;text\nB;B/Path;int\n;Item\nC;C/Path;bool\n",
        );
        // Replace within the Product scope.
        assert!(presets.save_preset(";Product", "B/Path", "Bee", "text"));
        assert_eq!(presets.lines[2], "Bee;B/Path;text");
        // New entry inserted at the top of the section.
        assert!(!presets.save_preset(";Product", "New/Path", "New", "GUID_Product"));
        assert_eq!(presets.lines[1], "New;New/Path;guid_product");
        assert_eq!(presets.lines[2], "A;A/Path;text");
        // Item scope insert.
        assert!(!presets.save_preset(";Item", "D/Path", "D", "bool"));
        assert_eq!(presets.lines[5], "D;D/Path;bool");
        // Delete within scope only.
        assert_eq!(presets.delete_preset(";Product", "A/Path"), 1);
        assert!(
            presets
                .lines
                .iter()
                .all(|line| !line.starts_with("A;A/Path"))
        );
        assert_eq!(presets.delete_preset(";Item", "A/Path"), 0);
        assert_eq!(presets.delete_preset("*", "C/Path"), 1);
    }
}
