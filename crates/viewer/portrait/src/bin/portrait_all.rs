//! Draws every portrait that the game's `assets.xml` lists, each with the game's own camera and
//! light, and puts them all on one contact sheet.
//!
//! `portrait_all <game folder> <assets.xml> <out folder> [WIDTHxHEIGHT] [own|default]`
//!
//! The game is opened once and one canvas draws them all. Every portrait is shown in its
//! sequence 10000 (the neutral idle), 2 seconds in, and saved as `<GUID>_<Name>.png`. The sheet is
//! saved beside the folder as `<out folder>_sheet.png`. `own` (the usual) takes the camera file
//! that each asset names, `default` the game's `default.portraitcam` for all of them.
use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use anno_files::game::Game;
use anno_files::png;
use anno_portrait::assets::{DEFAULT_CAMERA, PortraitAsset, portraits};
use anno_portrait::context::{Hidden, find};
use anno_portrait::{Canvas, Lighting, Portrait, PortraitCam, lighting};

const USAGE: &str =
    "usage: portrait_all <game folder> <assets.xml> <out folder> [WIDTHxHEIGHT] [own|default]";
/// The neutral idle of a portrait, and the moment of it that is drawn.
const SEQUENCE: i64 = 10000;
const SECONDS: f64 = 2.0;
/// Portraits in one row of the sheet.
const ACROSS: usize = 12;
/// The colour of the sheet where no portrait is, and of one that could not be drawn.
const EMPTY: [u8; 4] = [0, 0, 0, 255];
const FAILED: [u8; 4] = [150, 0, 0, 255];

/// The size of one picture: "256x320".
fn size_of(word: &str) -> Option<[u32; 2]> {
    let (wide, high) = word.split_once(['x', 'X'])?;
    let side = |own: &str| own.parse::<u32>().ok().filter(|own| (1..=4096).contains(own));
    Some([side(wide)?, side(high)?])
}

/// The cameras that were read so far, by their file.
struct Cameras<'a> {
    game: &'a Game,
    known: HashMap<String, Result<PortraitCam, String>>,
}

impl Cameras<'_> {
    fn of(&mut self, file: &str) -> Result<PortraitCam, String> {
        let read = || {
            let bytes = self.game.bytes(file)?;
            PortraitCam::read(&bytes).map_err(|why| format!("the camera {file}: {why}"))
        };
        self.known.entry(file.to_lowercase()).or_insert_with(read).clone()
    }
}

/// Draw one portrait; its pixels, and what there is to say about it.
fn one(
    game: &Game,
    canvas: &mut Canvas,
    cameras: &mut Cameras,
    asset: &PortraitAsset,
    camera: &str,
    size: [u32; 2],
) -> Result<(Vec<u8>, String), String> {
    let mut said = Vec::new();
    // A camera file that an asset names but the game does not have: the game's usual one.
    canvas.camera = Some(match cameras.of(camera) {
        Ok(own) => own,
        Err(why) => {
            said.push(format!("{why}; drawn with {DEFAULT_CAMERA}"));
            cameras.of(DEFAULT_CAMERA)?
        }
    });
    let portrait = Portrait::load(game, &asset.cfg)?;
    let left_out = canvas.take(&portrait)?;
    let pixels = canvas.draw(&portrait.bones(SEQUENCE, SECONDS), size)?;
    match portrait.sequences().iter().find(|own| own.id == SEQUENCE) {
        Some(own) if own.moves => {}
        Some(_) => said.push(format!("sequence {SEQUENCE} moves nothing, bind pose")),
        None => said.push(format!("no sequence {SEQUENCE}, bind pose")),
    }
    let notes = portrait.notes.len() + left_out.len();
    if notes > 0 {
        let first = portrait.notes.first().or(left_out.first()).cloned().unwrap_or_default();
        said.push(format!("{notes} notes, the first: {first}"));
    }
    Ok((pixels, said.join("; ")))
}

fn run(words: &[String]) -> Result<bool, String> {
    let [game, assets, out, rest @ ..] = words else { return Err(USAGE.into()) };
    let size = match rest.first() {
        Some(word) => size_of(word).ok_or(format!("no size of a picture: {word}\n{USAGE}"))?,
        None => [256, 320],
    };
    let own_camera = match rest.get(1).map(String::as_str) {
        None | Some("own") => true,
        Some("default") => false,
        Some(word) => return Err(format!("neither own nor default: {word}\n{USAGE}")),
    };
    let begins = Instant::now();
    let text = std::fs::read(assets).map_err(|why| format!("{assets} is not read: {why}"))?;
    let (all, left_out) = portraits(&String::from_utf8_lossy(&text));
    drop(text);
    left_out.iter().for_each(|what| println!("left out: {what}"));
    if all.is_empty() {
        return Err(format!("{assets} lists no asset with the template Portrait"));
    }
    std::fs::create_dir_all(out).map_err(|why| format!("the folder {out} is not made: {why}"))?;
    let listed = begins.elapsed();

    let begins = Instant::now();
    let game = Game::open(Path::new(game))
        .map_err(|why| format!("the game in {game} cannot be opened: {why}"))?;
    let light = Lighting::read(&game, lighting::DEFAULT)?;
    light.notes.iter().for_each(|note| println!("the light {}: {note}", light.file));
    let hidden = Hidden::new()?;
    // SAFETY: the context of `hidden` is current on this thread until it is dropped, after the
    // canvas has given back what it had.
    let mut canvas = unsafe { Canvas::new(&find) }?;
    canvas.lit(Some(&light));
    let opened = begins.elapsed();
    println!(
        "{} portraits; assets.xml read in {:.0} ms, game and card ready in {:.0} ms; {} (OpenGL {})",
        all.len(),
        listed.as_secs_f64() * 1000.0,
        opened.as_secs_f64() * 1000.0,
        hidden.card,
        hidden.version
    );

    let begins = Instant::now();
    let mut cameras = Cameras { game: &game, known: HashMap::new() };
    let [wide, high] = size.map(|side| side as usize);
    let rows = all.len().div_ceil(ACROSS);
    let mut sheet: Vec<u8> = EMPTY.repeat(ACROSS * wide * rows * high);
    let mut put = |number: usize, pixels: &[u8]| {
        let (row, column) = (number / ACROSS, number % ACROSS);
        for (line, own) in pixels.chunks_exact(wide * 4).enumerate() {
            let at = ((row * high + line) * ACROSS * wide + column * wide) * 4;
            sheet[at..at + wide * 4].copy_from_slice(own);
        }
    };
    let (mut done, mut slowest) = (0, (0.0_f64, String::new()));
    for (number, asset) in all.iter().enumerate() {
        let started = Instant::now();
        let camera = if own_camera { asset.camera() } else { DEFAULT_CAMERA };
        let place = format!("row {} column {}", number / ACROSS + 1, number % ACROSS + 1);
        // A fault inside the viewer's crates ends this portrait, not the run.
        let drawn = catch_unwind(AssertUnwindSafe(|| {
            one(&game, &mut canvas, &mut cameras, asset, camera, size)
        }))
        .unwrap_or_else(|fault| {
            let why = fault.downcast_ref::<String>().map(String::as_str);
            let why = why.or(fault.downcast_ref::<&str>().copied()).unwrap_or("unknown");
            Err(format!("a fault inside the drawing code: {why}"))
        });
        let saved = drawn.and_then(|(pixels, said)| {
            put(number, &pixels);
            let file = Path::new(out).join(format!("{}.png", asset.file_name()));
            let packed = png::packed(&pixels, wide, 4).ok_or("the picture is empty")?;
            std::fs::write(&file, packed).map_err(|why| format!("not written: {why}"))?;
            Ok(said)
        });
        let took = started.elapsed().as_secs_f64() * 1000.0;
        if took > slowest.0 {
            slowest = (took, asset.file_name());
        }
        let camera = camera.rsplit('/').next().unwrap_or(camera);
        match saved {
            Ok(said) => {
                done += 1;
                let said = if said.is_empty() { said } else { format!(" ({said})") };
                println!("ok     {} [{place}] {took:.0} ms, {camera}{said}", asset.file_name());
            }
            Err(why) => {
                put(number, &FAILED.repeat(wide * high));
                println!("FAILED {} [{place}] {}: {why}", asset.file_name(), asset.cfg);
            }
        }
    }
    canvas.forget();
    drop(hidden);
    let drew = begins.elapsed().as_secs_f64();
    let sheet_file = format!("{}_sheet.png", out.trim_end_matches(['/', '\\']));
    let packed = png::packed(&sheet, ACROSS * wide, 4).ok_or("the sheet is empty")?;
    std::fs::write(&sheet_file, packed)
        .map_err(|why| format!("{sheet_file}: not written: {why}"))?;
    println!(
        "{done} of {} portraits drawn, {} failed; all of them {drew:.1} s, {:.0} ms each, the \
         slowest {:.0} ms ({}); the sheet: {sheet_file}",
        all.len(),
        all.len() - done,
        drew * 1000.0 / all.len() as f64,
        slowest.0,
        slowest.1
    );
    Ok(done == all.len())
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    std::panic::set_hook(Box::new(|_| {}));
    let done = catch_unwind(|| run(&words)).unwrap_or_else(|fault| {
        let why = fault.downcast_ref::<String>().map(String::as_str);
        let why = why.or(fault.downcast_ref::<&str>().copied()).unwrap_or("unknown");
        Err(format!("a fault inside the drawing code: {why}"))
    });
    match done {
        Ok(true) => ExitCode::SUCCESS,
        // Some portraits failed; each was told in its own line.
        Ok(false) => ExitCode::from(2),
        Err(why) => {
            eprintln!("portrait_all: {why}");
            ExitCode::FAILURE
        }
    }
}
