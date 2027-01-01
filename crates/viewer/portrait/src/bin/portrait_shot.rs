//! Draws one portrait of Anno 1800 at one moment of one of its sequences and saves it as a PNG.
//!
//! `portrait_shot <game folder> <cfg path inside the game> <sequence id> <seconds> <width>
//! <height> <out.png> [degrees around] [camera file inside the game | -] [ambient name | -] [follow]`
//!
//! With a camera file the game's own framing is used, and with an ambient name the game's own
//! light ("Portrait Light " is the game's default for portraits); `-` leaves one out. `follow`
//! lets the sun of that light turn with the camera, as it does in a session of the game.
//!
//! The window that carries the OpenGL context is never shown. The game's folder is only read.
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use anno_files::game::Game;
use anno_files::png;
use anno_portrait::context::{Hidden, find};
use anno_portrait::{Canvas, Lighting, Portrait, PortraitCam};

const USAGE: &str = "usage: portrait_shot <game folder> <cfg path inside the game> <sequence id> \
                     <seconds> <width> <height> <out.png> [degrees around] [camera file | -] \
                     [ambient name | -] [follow]";

/// What the command line asks for.
struct Asked {
    game: String,
    cfg: String,
    sequence: i64,
    seconds: f64,
    size: [u32; 2],
    out: String,
    around: f64,
    camera: Option<String>,
    ambient: Option<String>,
    follows: bool,
}

fn asked(words: &[String]) -> Result<Asked, String> {
    let [game, cfg, sequence, seconds, wide, high, out, rest @ ..] = words else {
        return Err(USAGE.into());
    };
    let number = |what: &str, word: &String| {
        word.parse::<f64>()
            .ok()
            .filter(|own| own.is_finite())
            .ok_or(format!("{what} is no number: {word}\n{USAGE}"))
    };
    let side = |what: &str, word: &String| {
        word.parse::<u32>()
            .ok()
            .filter(|own| (1..=8192).contains(own))
            .ok_or(format!("{what} has to be 1 to 8192: {word}\n{USAGE}"))
    };
    Ok(Asked {
        game: game.clone(),
        cfg: cfg.clone(),
        sequence: sequence
            .parse()
            .map_err(|_| format!("the sequence id is no whole number: {sequence}\n{USAGE}"))?,
        seconds: number("seconds", seconds)?,
        size: [side("the width", wide)?, side("the height", high)?],
        out: out.clone(),
        around: rest.first().map_or(Ok(0.0), |word| number("degrees around", word))?,
        camera: rest.get(1).filter(|word| *word != "-").cloned(),
        ambient: rest.get(2).filter(|word| *word != "-").cloned(),
        follows: rest.get(3).is_some_and(|word| word == "follow"),
    })
}

fn run(words: &[String]) -> Result<String, String> {
    let asked = asked(words)?;
    let begins = Instant::now();
    let game = Game::open(Path::new(&asked.game))
        .map_err(|why| format!("the game in {} cannot be opened: {why}", asked.game))?;
    let opened = begins.elapsed();

    let begins = Instant::now();
    let portrait = Portrait::load(&game, &asked.cfg)?;
    let camera = match &asked.camera {
        Some(file) => Some(
            game.bytes(file)
                .and_then(|bytes| PortraitCam::read(&bytes))
                .map_err(|why| format!("the camera {file}: {why}"))?,
        ),
        None => None,
    };
    let lighting = match &asked.ambient {
        Some(name) => Some(Lighting::read(&game, name)?),
        None => None,
    };
    for note in lighting.iter().flat_map(|own| &own.notes) {
        eprintln!("note: the light: {note}");
    }
    let loaded = begins.elapsed();
    for note in &portrait.notes {
        eprintln!("note: {note}");
    }
    let known = portrait.sequences().iter().find(|own| own.id == asked.sequence);
    match known {
        Some(own) if own.moves => {}
        Some(_) => {
            eprintln!("note: sequence {} moves nothing; the bind pose is shown", asked.sequence)
        }
        None => {
            let all: Vec<String> =
                portrait.sequences().iter().map(|own| own.id.to_string()).collect();
            let what = "is not in the file; the bind pose is shown. It has";
            eprintln!("note: sequence {} {what}: {}", asked.sequence, all.join(" "));
        }
    }

    let begins = Instant::now();
    let hidden = Hidden::new()?;
    // SAFETY: the context of `hidden` is current on this thread until it is dropped, after the
    // canvas has given back what it had.
    let mut canvas = unsafe { Canvas::new(&find) }?;
    canvas.yaw = asked.around.to_radians();
    canvas.camera = camera;
    canvas.sun_follows = asked.follows;
    canvas.lit(lighting.as_ref());
    let drawn = canvas.take(&portrait).and_then(|left_out| {
        left_out.iter().for_each(|name| eprintln!("note: texture not usable: {name}"));
        let bones = portrait.bones(asked.sequence, asked.seconds);
        canvas.draw(&bones, asked.size)
    });
    canvas.forget();
    let card = format!("{} (OpenGL {})", hidden.card, hidden.version);
    drop(hidden);
    let pixels = drawn?;
    let drew = begins.elapsed();

    let begins = Instant::now();
    let file = png::packed(&pixels, asked.size[0] as usize, 4).ok_or("the picture is empty")?;
    std::fs::write(&asked.out, file)
        .map_err(|why| format!("{} is not written: {why}", asked.out))?;
    let saved = begins.elapsed();
    let ms = |own: std::time::Duration| own.as_secs_f64() * 1000.0;
    Ok(format!(
        "{}: game open {:.0} ms, load {:.0} ms, draw {:.0} ms, png {:.0} ms; {} triangles, {} bones, \
         {} textures; {card}",
        asked.out,
        ms(opened),
        ms(loaded),
        ms(drew),
        ms(saved),
        portrait.first_like.len() / 3,
        portrait.bone_count(),
        portrait.pictures.len(),
    ))
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    // A fault inside the viewer's crates is told like any other error, not as a crash.
    std::panic::set_hook(Box::new(|_| {}));
    let done = std::panic::catch_unwind(|| run(&words)).unwrap_or_else(|fault| {
        let why = fault.downcast_ref::<String>().map(String::as_str);
        let why = why.or(fault.downcast_ref::<&str>().copied()).unwrap_or("unknown");
        Err(format!("a fault inside the drawing code: {why}"))
    });
    match done {
        Ok(told) => {
            println!("{told}");
            ExitCode::SUCCESS
        }
        Err(why) => {
            eprintln!("portrait_shot: {why}");
            ExitCode::FAILURE
        }
    }
}
