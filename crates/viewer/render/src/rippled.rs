//! Sheets that the wind ripples (WIND_RIPPLES_ENABLED), in the passes that draw only shapes. Both
//! games move their corners in the shadow of the sun as in the picture: `vsShadow` of each game's
//! own model_footer.fxh calls ApplyWindRipplesVS.
//!
//! In the shadows of the lamps of Anno 117 they are stiff, as in the game: the call is taken out of
//! `vsLocalShadow` (lamp_shadows_117.rs).
use crate::gl::{Gl, TEXTURE_2D, TEXTURE0};
use crate::program::Program;
use crate::scene::{Material, Value};
use crate::usual;

const ON: &str = "u_ripple_on";

/// Whether its corners move, not only its surface as that of cloth does.
pub fn moves(material: &Material) -> bool {
    let is_on = |value: &Value| matches!(value, Value::Ints(1, own) if own[..] == [1]);
    material.apart.iter().any(|(name, value)| name == ON && is_on(value))
}

/// What is drawn next moves like that *sheet*; None: it has no ripples.
pub fn bind(gl: &Gl, program: &mut Program, sheet: Option<&Material>) {
    let Some(sheet) = sheet else {
        return program.set_one(gl, ON, &Value::Ints(1, vec![0]));
    };
    for (name, value) in sheet.apart.iter().filter(|own| own.0.starts_with("u_ripple_")) {
        program.set_one(gl, name, value);
    }
    let picture = usual::unit("u_wind_ripple");
    for &(unit, texture) in sheet.apart_textures.iter().filter(|own| Some(own.0) == picture) {
        program.set_one(gl, "u_wind_ripple", &Value::Ints(1, vec![unit as i32]));
        gl.glActiveTexture(TEXTURE0 + unit);
        gl.glBindTexture(TEXTURE_2D, texture);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_model_moves_its_corners() {
        let of = |kind: i32| Material {
            apart: vec![(ON.into(), Value::Ints(1, vec![kind]))],
            ..Material::default()
        };
        assert!(moves(&of(1)));
        assert!(!moves(&of(2)) && !moves(&Material::default()));
    }
}
