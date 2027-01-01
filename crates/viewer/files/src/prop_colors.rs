//! The colours of Anno 1800's props: a .prp can list several, and every placed prop takes one of them.
//!
//! The twin of app/prop_colors_1800.py: the reader 0x141f05280, the number of a prop 0x141d82c70, the pick 0x141f06d90,
//! and the packing 0x141d83480, which keeps half of a colour in 255 steps.
use crate::cfg::Node;
use crate::program::Program;

type Color = [f64; 3];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropColors {
    /// How many random numbers a prop can have, from 0 on. The number modulo the count of its colours picks one.
    pub randoms: u32,
    full: f32,
    half: f32,
    /// The bits of blue that are kept.
    kept: u8,
    /// By what functions_prop.fxh UnpackPropColor divides red, green and blue.
    parts: Color,
}

impl PropColors {
    /// *source*: functions_prop.fxh without spaces.
    pub(crate) fn read(program: &Program, source: &str) -> Option<Self> {
        let code = |at, form: &str| program.located(at, form);
        let factor = u32::from_le_bytes(code(0x141D82CAC, "b8????????")?.1[1..].try_into().ok()?);
        let shift = code(0x141D82CC0, "c1fa??")?.1[2];
        let float = |at, form: &str| {
            let (at, code) = code(at, form)?;
            let step = i32::from_le_bytes(code[4..].try_into().ok()?);
            Some(f32::from_le_bytes(program.exactly((at + 8).checked_add_signed(step.into())?)?))
        };
        let part = |name: &str, shift: u8| {
            let (_, after) =
                source.split_once(&format!("color.{name}=((packed>>{shift})&0xff)/"))?;
            let end = after
                .find(|letter: char| !letter.is_ascii_digit() && letter != '.')
                .unwrap_or(after.len());
            after[..end].parse().ok()
        };
        // A number of 32 bits times the factor, 32 + shift bits down: that divides it.
        let divisor = 2_f64.powi(32 + i32::from(shift)) / f64::from(factor);
        Some(Self {
            randoms: divisor.round() as u32,
            full: float(0x141D834CD, "f30f1035????????")?,
            half: float(0x141D835E0, "f30f100d????????")?,
            kept: code(0x141D8367E, "83e2??")?.1[2],
            parts: [part("r", 16)?, part("g", 8)?, part("b", 0)?],
        })
    }

    /// The colour as the shader unpacks it, before it is made linear.
    pub(crate) fn unpacked(&self, color: Color) -> Color {
        let mut steps =
            color.map(|value| ((value as f32 * self.half) * self.full + self.half) as i64 as u8);
        steps[2] &= self.kept;
        std::array::from_fn(|channel| f64::from(steps[channel]) / self.parts[channel])
    }
}

/// The colours that a `<Prop>` lists, as the file writes them. A part that it leaves out is 1.
pub(crate) fn listed(prop: &Node) -> Vec<Color> {
    let Some(node) = prop.child("colors") else { return Vec::new() };
    let count = node.value("count").parse().unwrap_or(0_usize);
    let part =
        |index: usize, name: &str| node.number(&format!("color{index}.{name}")).unwrap_or(1.0);
    (0..count).map(|index| ["r", "g", "b"].map(|name| part(index, name))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_color_is_kept_in_steps() {
        let own = PropColors { randoms: 3, full: 255.0, half: 0.5, kept: 0xfc, parts: [127.5; 3] };
        assert_eq!(own.unpacked([1.0, 0.0, 1.0]), [128.0 / 127.5, 0.0, 128.0 / 127.5]);
        let node =
            Node::read("<Prop><Colors><Count>2</Count><Color1.g>0.5</Color1.g></Colors></Prop>");
        assert_eq!(listed(&node.children[0]), [[1.0; 3], [1.0, 0.5, 1.0]]);
    }
}
