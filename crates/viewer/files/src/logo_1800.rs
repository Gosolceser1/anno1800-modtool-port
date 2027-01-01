//! The logo of a player on the airships of Anno 1800: `model_decal.fx` with TEXTURE_ATLAS_ENABLED.
//!
//! PROVEN, Anno1800.exe: 0x14106ce50 takes the logo of the owner (0x1409ba850) and gives its number to the parts that
//! are called player_logo. A number is no more than the order in which the logos came (0x14084976a), so only the file
//! counts. Without an owner who has one it is that of one asset (0x1409ba968); its small picture is taken: +0x18 of
//! what 0x14232e670 reads, `MiniLogo`. `model_common.fxh` multiplies the diffuse picture, or half grey without one, by it, and the colour of the
//! owner takes the place of the object's.
use crate::assets::{self, Reading, Wanted};
use crate::catalogue;
use crate::cfg::Node;
use crate::game::{Game, Which};
use crate::program::Program;

/// `mov rcx, [assets]; mov edx, ??; mov rax, [rcx]; call [rax+18h]` and what follows.
const USUAL: (u64, &str) = (
    0x1_409B_A968,
    "48 8b 0d ?? ?? ?? ?? ba ?? ?? ?? ?? 48 8b 01 ff 50 18 48 85 c0 74 0c 48 8b c8 48 83 c4 38 e9",
);
const NUMBER: std::ops::Range<usize> = 8..12;
const TAG: &[u8] = b"<MiniLogo";

/// The shipped file with the logo that an object without an owner has. Err: NOT FOUND.
pub(crate) fn read(game: &Game) -> Result<String, String> {
    if game.which != Which::Anno1800 {
        return Err("only Anno 1800 has it".into());
    }
    let program = Program::open(&game.exe())?;
    let code = program.located(USUAL.0, USUAL.1).map(|own| own.1);
    let number = code.and_then(|own| own[NUMBER].try_into().ok()).map(i32::from_le_bytes);
    let number = number.ok_or("which logo an object without an owner has")?;
    let from = catalogue::sources(game.which).assets;
    let text = game.together(from)?;
    let entries = Wanted::new(b"", TAG)
        .and_then(|wanted| assets::entries(&text, &wanted, Reading::Bytes))
        .ok_or_else(|| format!("{from}: not readable"))?;
    let own = entries.iter().find(|own| own.guid == i64::from(number));
    let own = own.ok_or_else(|| format!("{from}: the logo {number}"))?;
    let node = Node::read(&String::from_utf8_lossy(&text[own.start as usize..own.end as usize]));
    let named = node.find("minilogo").map(|own| own.text.to_lowercase());
    let named = named.ok_or_else(|| format!("{from}: the picture of the logo {number}"))?;
    game.pick(&named).ok_or_else(|| format!("the game does not have {named}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "reads the installed game"]
    fn a_flag_has_a_place_on_the_logo_for_every_corner() {
        let folder = "C:/Program Files (x86)/Steam/steamapps/common/Anno 1800";
        let game = Game::open(folder.as_ref()).unwrap();
        let flag = "data/graphics/props/flags/building_playerlogo_flag/rdm/flag_01.rdm";
        let model = crate::rdm::read(&game.bytes(flag).unwrap(), false).unwrap();
        for mesh in &model.meshes {
            assert_eq!(mesh.second_uvs.len(), mesh.positions.len());
            let across = mesh.second_uvs.iter().map(|own| own[0]);
            assert!(across.clone().fold(f32::MIN, f32::max) > across.fold(f32::MAX, f32::min));
        }
        assert!(game.logo().is_ok());
    }
}
