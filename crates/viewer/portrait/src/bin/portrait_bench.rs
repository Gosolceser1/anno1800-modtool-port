//! Measures what a live view of portraits costs: frames one after the other, changing from one
//! portrait to the next, and the memory of the process.
//!
//! `portrait_bench <game folder> <assets.xml> [frames]`
//!
//! Every frame is drawn off screen with the game's usual camera and read back, as a tool does that
//! shows it in a window of its own. Nothing is written; the numbers are printed.
use std::ffi::c_void;
use std::path::Path;
use std::process::ExitCode;
use std::time::Instant;

use anno_files::game::Game;
use anno_portrait::assets::{DEFAULT_CAMERA, portraits};
use anno_portrait::context::{Hidden, find};
use anno_portrait::{Canvas, Lighting, Portrait, PortraitCam, lighting};

const USAGE: &str = "usage: portrait_bench <game folder> <assets.xml> [frames]";
const SEQUENCE: i64 = 10000;
/// Seconds from one frame to the next.
const STEP: f64 = 1.0 / 30.0;
/// The sizes of a live view that are measured, and how many portraits are changed between.
const SIZES: [[u32; 2]; 2] = [[360, 266], [180, 133]];
const CHANGED: usize = 14;

/// PROCESS_MEMORY_COUNTERS of Windows.
#[repr(C)]
#[derive(Default)]
struct Counters {
    size: u32,
    faults: u32,
    peak_working_set: usize,
    working_set: usize,
    quota: [usize; 4],
    pagefile: usize,
    peak_pagefile: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetCurrentProcess() -> *mut c_void;
    fn K32GetProcessMemoryInfo(process: *mut c_void, counters: *mut Counters, size: u32) -> i32;
}

/// The megabytes of this process that are in memory now, and those that are its own alone.
fn memory() -> [f64; 2] {
    let mut own = Counters { size: size_of::<Counters>() as u32, ..Counters::default() };
    // SAFETY: the handle of the own process needs no closing; Windows writes `size` bytes at most
    // into the counters, which are that long.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut own, own.size) };
    [own.working_set, own.pagefile].map(|bytes| bytes as f64 / 1_048_576.0)
}

fn say_memory(when: &str) {
    let [held, own] = memory();
    println!("memory {when}: working set {held:.0} MB, private {own:.0} MB");
}

/// Mean, median and the most of some milliseconds.
fn spread(all: &[f64]) -> String {
    let mut sorted = all.to_vec();
    sorted.sort_by(f64::total_cmp);
    let mean = sorted.iter().sum::<f64>() / sorted.len().max(1) as f64;
    let median = sorted.get(sorted.len() / 2).copied().unwrap_or(0.0);
    format!("mean {mean:.2} median {median:.2} max {:.2}", sorted.last().copied().unwrap_or(0.0))
}

/// The milliseconds since *since*.
fn took(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

/// Frames of one portrait, one after the other.
fn frames(canvas: &mut Canvas, portrait: &Portrait, size: [u32; 2], count: usize, timed: bool) {
    canvas.timed = timed;
    let (mut pose, mut draw, mut read, mut whole) = (vec![], vec![], vec![], vec![]);
    for frame in 0..count {
        let begins = Instant::now();
        let bones = portrait.bones(SEQUENCE, frame as f64 * STEP);
        pose.push(took(begins));
        if canvas.draw(&bones, size).is_err() {
            println!("frame {frame} was not drawn");
            return;
        }
        draw.push(canvas.spent.draw * 1000.0);
        read.push(canvas.spent.read * 1000.0);
        whole.push(took(begins));
    }
    let how = if timed { "the card waited for before the read" } else { "as a tool draws" };
    println!("{count} frames of {}x{} ({how}), ms a frame:", size[0], size[1]);
    println!("  whole  {}", spread(&whole));
    println!("  pose   {}", spread(&pose));
    println!("  draw   {}", spread(&draw));
    println!("  read   {}", spread(&read));
}

fn run(words: &[String]) -> Result<(), String> {
    let [game, assets, rest @ ..] = words else { return Err(USAGE.into()) };
    let count = match rest.first() {
        Some(word) => word.parse::<usize>().map_err(|_| format!("no number: {word}\n{USAGE}"))?,
        None => 300,
    };
    let text = std::fs::read(assets).map_err(|why| format!("{assets} is not read: {why}"))?;
    let (all, _) = portraits(&String::from_utf8_lossy(&text));
    drop(text);
    // Every model once, in the order of the assets.
    let mut files: Vec<&str> = Vec::new();
    for asset in &all {
        if !files.iter().any(|own| own.eq_ignore_ascii_case(&asset.cfg)) {
            files.push(&asset.cfg);
        }
    }
    say_memory("at the start");
    let begins = Instant::now();
    let game = Game::open(Path::new(game))
        .map_err(|why| format!("the game in {game} cannot be opened: {why}"))?;
    let light = Lighting::read(&game, lighting::DEFAULT)?;
    let hidden = Hidden::new()?;
    // SAFETY: the context of `hidden` is current on this thread until it is dropped, after the
    // canvas has given back what it had.
    let mut canvas = unsafe { Canvas::new(&find) }?;
    canvas.lit(Some(&light));
    canvas.camera = Some(PortraitCam::read(&game.bytes(DEFAULT_CAMERA)?)?);
    println!("game and card ready in {:.0} ms; {}", took(begins), hidden.card);
    say_memory("with the game open and an empty canvas");

    let busts = |file: &&str| Portrait::load(&game, file).ok().filter(Portrait::is_skinned);
    let first = files.first().and_then(busts).ok_or("the first portrait is not read")?;
    canvas.take(&first)?;
    let begins = Instant::now();
    canvas.draw(&first.bones(SEQUENCE, 0.0), SIZES[0])?;
    println!("the very first frame (the card makes its programs): {:.0} ms", took(begins));
    say_memory("with 1 portrait loaded and drawn");
    for size in SIZES {
        frames(&mut canvas, &first, size, count, true);
        frames(&mut canvas, &first, size, count, false);
    }
    let begins = Instant::now();
    for frame in 0..count {
        canvas.draw_cut_out(&first.bones(SEQUENCE, frame as f64 * STEP), SIZES[0])?;
    }
    println!(
        "{count} frames of 360x266 without a background (drawn twice): mean {:.2} ms",
        took(begins) / count.max(1) as f64
    );

    // From one portrait to the next: read it, put it on the card, draw its first frame.
    let mut kept = Vec::new();
    for pass in ["cold", "a second time"] {
        let (mut load, mut take, mut draw, mut whole) = (vec![], vec![], vec![], vec![]);
        kept.clear();
        for file in files.iter().take(CHANGED) {
            let begins = Instant::now();
            let portrait = Portrait::load(&game, file)?;
            load.push(took(begins));
            let taken = Instant::now();
            canvas.take(&portrait)?;
            take.push(took(taken));
            let drawn = Instant::now();
            canvas.draw(&portrait.bones(SEQUENCE, 0.0), SIZES[0])?;
            draw.push(took(drawn));
            whole.push(took(begins));
            kept.push(portrait);
        }
        println!("changing between {} portraits, {pass}, ms each:", kept.len());
        println!("  whole        {}", spread(&whole));
        println!("  read files   {}", spread(&load));
        println!("  to the card  {}", spread(&take));
        println!("  first frame  {}", spread(&draw));
    }
    let (mut take, mut draw) = (vec![], vec![]);
    for portrait in &kept {
        let begins = Instant::now();
        canvas.take(portrait)?;
        take.push(took(begins));
        let drawn = Instant::now();
        canvas.draw(&portrait.bones(SEQUENCE, 0.0), SIZES[0])?;
        draw.push(took(drawn));
    }
    println!("changing between {} portraits that are kept in memory, ms each:", kept.len());
    println!("  to the card  {}", spread(&take));
    println!("  first frame  {}", spread(&draw));
    say_memory(&format!("with {} portraits kept, one of them on the card", kept.len()));

    for file in files.iter().skip(CHANGED) {
        let portrait = Portrait::load(&game, file)?;
        canvas.take(&portrait)?;
        canvas.draw(&portrait.bones(SEQUENCE, 0.0), SIZES[0])?;
        kept.push(portrait);
    }
    let models = kept.len();
    say_memory(&format!("with all {models} models of the {} portraits kept", all.len()));
    kept.clear();
    kept.shrink_to_fit();
    say_memory("with the kept portraits dropped");
    canvas.forget();
    say_memory("after Canvas::forget");
    drop(canvas);
    drop(hidden);
    say_memory("with the canvas and the context gone");
    drop(game);
    say_memory("with the game closed");
    Ok(())
}

fn main() -> ExitCode {
    let words: Vec<String> = std::env::args().skip(1).collect();
    match std::panic::catch_unwind(|| run(&words)) {
        Ok(Ok(())) => ExitCode::SUCCESS,
        Ok(Err(why)) => {
            eprintln!("portrait_bench: {why}");
            ExitCode::FAILURE
        }
        Err(_) => {
            eprintln!("portrait_bench: a fault inside the drawing code");
            ExitCode::FAILURE
        }
    }
}
