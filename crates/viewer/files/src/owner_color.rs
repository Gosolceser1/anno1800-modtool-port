//! The colour of an owner on flags, sails and whatever else is dyed (app/owner_colour.py).
//!
//! What is looked at has no owner, so it takes the first colour of the game's own list, the viewer's own choice. Anno
//! 1800 has the colour in the list itself; Anno 117 lists assets, and of one the colour in the game without a mode for
//! colour-blind people counts. The shaders of both games keep it in 12 bits and square it (1800 model_base.fxh
//! GetObjectDyeColor, 117 functions_model.fxh UnpackColor12Bit): how many steps a colour has is read there.
//! Both programs keep the high bits of each channel and cut off the rest, they do not round: Anno1800.exe
//! 0x141caad97 to 0x141caade5, Anno117.exe 0x14231ca38 to 0x14231ca78 (CModelConfig::BuildInstanceData).
use crate::catalogue::sources;
use crate::game::{Game, Which};
use crate::shaders::squeezed;

const BASIS: &str = "data/shaders/include/functions.fxh";
const SQUARE: &str = "float3FastGammaToLinear(float3x){returnx*x;}";
/// How a shader source without spaces unpacks the red.
const RED: &str = "color.r=((colorInt>>8)&0xf)*scale;";

/// What is between *from* and *to*, and what follows.
fn between<'a>(text: &'a str, from: &str, to: &str) -> Option<&'a str> {
    Some(text.split_once(from)?.1.split_once(to)?.0)
}

fn first(which: Which, assets: &str) -> Option<i64> {
    let list = between(assets, "<ParticipantColors>", "</ParticipantColors>")?;
    let own = match which {
        Which::Anno1800 => {
            between(between(list, "<Color1>", "</Color1>")?, "<ParticipantColor>", "<")?
        }
        Which::Anno117 => {
            let guid = between(list, "<Color>", "</Color>")?.trim();
            let asset = between(assets, &format!("<GUID>{guid}</GUID>"), "</Asset>")?;
            let shown = between(asset, "<ParticipantInGameColor>", "</ParticipantInGameColor>")?;
            between(shown, "<None>", "</None>")?
        }
    };
    own.trim().parse().ok()
}

/// How many steps the shader gives a channel.
fn steps(source: &str) -> Option<f64> {
    let source = squeezed(source);
    let (before, _) = source.split_once(RED)?;
    let own = before.rsplit_once("floatscale=1.0/")?.1;
    own.split_once(';')?.0.parse().ok()
}

fn unpacked(color: i64, steps: f64) -> [f64; 3] {
    [16, 8, 0].map(|shift| {
        let cut = u8::BITS - (steps as u32).count_ones();
        (f64::from((color >> shift) as u8 >> cut) / steps).powi(2)
    })
}

/// As the shaders multiply with it. Err: NOT FOUND.
pub fn read(game: &Game) -> Result<[f64; 3], String> {
    let shader = match game.which {
        Which::Anno1800 => "data/shaders/include/model_base.fxh",
        Which::Anno117 => "data/shaders/include/functions_model.fxh",
    };
    let source =
        |name: &str| game.bytes(name).map(|own| String::from_utf8_lossy(&own).into_owned());
    let steps = steps(&source(shader)?).ok_or(format!("{shader}: how a dye is unpacked"))?;
    if !squeezed(&source(BASIS)?).contains(SQUARE) {
        return Err(format!("{BASIS}: how a dye is made linear"));
    }
    let assets = game.together(sources(game.which).assets)?;
    let color = first(game.which, &String::from_utf8_lossy(&assets));
    Ok(unpacked(color.ok_or("the first colour of an owner")?, steps))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_owner_gives_the_colour() {
        let old = "<ParticipantColors><Color1><ParticipantColor>-13019533</ParticipantColor></Color1>\
                   <Color2><ParticipantColor>5</ParticipantColor></Color2></ParticipantColors>";
        assert_eq!(first(Which::Anno1800, old), Some(-13_019_533));
        let new = "<Asset><GUID>7</GUID><ParticipantUIColor><None>1</None></ParticipantUIColor>\
                   <ParticipantInGameColor><Tritanopia>2</Tritanopia><None>3</None>\
                   </ParticipantInGameColor></Asset>\
                   <ParticipantColors><Item><Color>7</Color></Item></ParticipantColors>";
        assert_eq!(first(Which::Anno117, new), Some(3));
        assert_eq!(first(Which::Anno1800, new), None);
    }

    #[test]
    fn a_colour_is_kept_in_steps() {
        let source =
            "float scale = 1.0 / 15.0; float4 color; color.r = ((colorInt >> 8) & 0xf) * scale;";
        assert_eq!(steps(source), Some(15.0));
        assert_eq!(unpacked(0xff_8f_0f, 15.0), [1.0, (8.0_f64 / 15.0).powi(2), 0.0]);
    }

    /// ANNO_GAMES: folders of games, `;` between them.
    #[test]
    #[ignore]
    fn a_game_has_one() {
        for folder in std::env::var("ANNO_GAMES").unwrap().split(';') {
            let game = Game::open(std::path::Path::new(folder)).unwrap();
            println!("{:?} {:?}", game.which, read(&game));
        }
    }
}
