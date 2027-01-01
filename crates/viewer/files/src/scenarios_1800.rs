//! Where Anno 1800 has the assets of its scenarios: files of their own, laid over assets.xml while one is played.
//!
//! PROVEN (Anno1800.exe): 0x142046dc0 asks the asset of the scenario for `ScenarioAssetFile` (0x142039ef0, called at
//! 0x142046ea6) and changes one part of that way into another (0x142046f34 to 0x142046fb6), because the shipped files
//! stand elsewhere than those of the makers. An asset in them says with `ScenarioBaseAssetGUID` which one it lies over
//! (0x142034350).
use crate::operands::place;
use crate::plans::memmem;
use crate::program::Program;

/// `cmp byte [rdi+120h], 0`, a jump, and then each of the two parts goes into a text.
const PARTS: (u64, &str) = (
    0x1_4204_6F34,
    "80 bf 20 01 00 00 00 0f 84 ?? ?? ?? ?? 48 8d 15 ?? ?? ?? ?? 48 8d 4c 24 70 e8 ?? ?? ?? ?? 90 48 8d 15 ?? ?? ?? ??",
);
const FILE: [&[u8]; 2] = [b"<ScenarioAssetFile>", b"<"];

/// The names of the files that *assets* (assets.xml) names, as they are shipped.
pub fn files(program: &Program, assets: &[u8]) -> Result<Vec<String>, String> {
    let parts = || {
        let (at, code) = program.located(PARTS.0, PARTS.1)?;
        let text = |end| program.wide_text(place(at, &code, end, end)?);
        Some([text(20)?, text(38)?])
    };
    let [from, to] = parts()
        .ok_or("NOT FOUND, where the assets of scenarios are: their objects have no names")?;
    Ok(named(assets).map(|own| own.replace(&from, &to)).collect())
}

fn named(assets: &[u8]) -> impl Iterator<Item = String> {
    let mut rest = assets;
    std::iter::from_fn(move || {
        rest = &rest[memmem(rest, FILE[0])? + FILE[0].len()..];
        let end = memmem(rest, FILE[1])?;
        Some(String::from_utf8_lossy(&rest[..end]).trim().to_owned())
    })
    .filter(|own| !own.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_scenario_names_its_file() {
        let text = b"<A><ScenarioAssetFile>data/one.xml</ScenarioAssetFile><ScenarioAssetFile></ScenarioAssetFile>
            <ScenarioAssetFile> data/two.xml</ScenarioAssetFile></A>";
        assert_eq!(named(text).collect::<Vec<_>>(), ["data/one.xml", "data/two.xml"]);
        assert_eq!(named(b"<A/>").count(), 0);
    }
}
