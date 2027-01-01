//! The live portrait of the speaker in the Docklands and the Research window.
//!
//! The tests with the game need `MODTOOL_ASSETS_XML` (its unpacked assets.xml)
//! and `MODTOOL_LIVE_PORTRAITS_GAME` (its folder, which is only read).
//! `MODTOOL_LIVE_PORTRAITS_PROOFS` names a folder for pictures of what the
//! windows show: the still picture and a frame of the live one, side by side,
//! and six frames of the live one, half a second apart.
//! `MODTOOL_LIVE_PORTRAITS_MEASURE` is for how many seconds the cost of a
//! portrait is measured, watched and not watched.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use image::RgbaImage;

use super::*;
use crate::editors::docklands_app::DocklandsApp;
use crate::editors::live_portrait::measure::{Cost, memory_megabytes, start_told};
use crate::editors::live_portrait::{
    Front, GAME_ENV, test_alone as alone, test_front, test_real_game, test_stats,
};
use crate::editors::research_app::ResearchApp;
use crate::program::app::EditorKind;

/// How long a portrait is waited for; a computer that is busy with other
/// work was seen to need 14 seconds for the first one.
const PATIENCE: Duration = Duration::from_secs(60);

/// A window with the files that the program ships with, and without the
/// objects of the game, which a picture of the speaker does not need.
fn options(editor: EditorKind) -> LaunchOptions {
    let shipped = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ModTool_5.5/ModTool");
    LaunchOptions {
        editor,
        modtool_dir: Some(shipped),
        no_load: true,
        ..Default::default()
    }
}

fn docklands() -> DocklandsApp {
    DocklandsApp::new(options(EditorKind::Docklands)).expect("the Docklands window")
}

fn research() -> ResearchApp {
    ResearchApp::new(options(EditorKind::Research)).expect("the Research window")
}

/// The picture that the control of the speaker shows.
fn shown(window: &FeatureWindow) -> RgbaImage {
    let var = window.feature.speaker.var;
    let handle = window.form.image_bitmap_handle(var).expect("a picture");
    crate::ui::pictures::pixels(handle as _).expect("its pixels")
}

/// Let the loop of the window come round for `long`, as it does while it is open.
fn run_for(window: &mut FeatureWindow, long: Duration) {
    let begins = Instant::now();
    while begins.elapsed() < long {
        window.tick_speaker();
        pump_messages(5);
    }
}

/// Run the loop until the control shows another picture than `before`; how
/// long that took.
fn changes_within(window: &mut FeatureWindow, before: &RgbaImage) -> Option<Duration> {
    let begins = Instant::now();
    while begins.elapsed() < PATIENCE {
        run_for(window, Duration::from_millis(10));
        if shown(window) != *before {
            return Some(begins.elapsed());
        }
    }
    None
}

/// How much two pictures differ where `part` says so: the mean difference of
/// a colour value, of 255.
fn difference(one: &RgbaImage, other: &RgbaImage, part: impl Fn(u32, u32) -> bool) -> f64 {
    let (mut sum, mut count) = (0_u64, 0_u64);
    for (x, y, pixel) in one.enumerate_pixels() {
        if part(x, y) {
            let there = other.get_pixel(x, y).0;
            for channel in 0..3 {
                sum += u64::from(pixel.0[channel].abs_diff(there[channel]));
                count += 1;
            }
        }
    }
    sum as f64 / count.max(1) as f64
}

/// Where somebody stands before the `wall` in a picture: the first row with
/// eight pixels that are not wall, and the first and the last column with
/// eight of them in the upper half, where the head is. The fading edges are
/// left out.
fn figure(picture: &RgbaImage, wall: &RgbaImage) -> [u32; 3] {
    let stands = |x, y| {
        let (own, wall) = (picture.get_pixel(x, y).0, wall.get_pixel(x, y).0);
        (0..3).any(|channel| own[channel].abs_diff(wall[channel]) > 40)
    };
    let (width, height) = picture.dimensions();
    let across = 10..width - 10;
    let row = |y: &u32| across.clone().filter(|&x| stands(x, *y)).count() >= 8;
    let column = |x: &u32| (0..height / 2).filter(|&y| stands(*x, y)).count() >= 8;
    let top = (0..height).find(row);
    let (left, right) = (
        across.clone().find(column),
        across.clone().rev().find(column),
    );
    [top, left, right].map(Option::unwrap_or_default)
}

/// No frame comes while nobody can look at the picture.
fn stands_still(window: &mut FeatureWindow, why: &str) {
    // The frame that was being drawn may still come.
    run_for(window, Duration::from_secs(2));
    let frames = window.test_live().frames;
    run_for(window, Duration::from_secs(1));
    assert_eq!(window.test_live().frames, frames, "no frame while {why}");
}

fn moves_again(window: &mut FeatureWindow) {
    let frames = window.test_live().frames;
    let begins = Instant::now();
    while window.test_live().frames == frames && begins.elapsed() < PATIENCE {
        run_for(window, Duration::from_millis(10));
    }
    assert!(window.test_live().frames > frames, "frames again");
}

/// The speaker's picture is the still one first and then the game's portrait
/// of them, which moves and is framed like the still one.
fn the_speaker_is_shown_alive(window: &mut FeatureWindow, game: &(PathBuf, PathBuf), name: &str) {
    let (var, portrait) = (window.feature.speaker.var, window.feature.speaker.portrait);
    let still = shown(window);
    assert_eq!(still.dimensions(), (225, 269), "as the window shows it");
    let before = test_stats();
    let memory_before = memory_megabytes().0;

    // Try other framings than the window's own: "1.2,0.05" is 1.2 times
    // nearer and a twentieth of the picture lower.
    let framing = std::env::var("MODTOOL_LIVE_PORTRAITS_FRAMING").ok();
    let framing = framing.and_then(|own| {
        let (zoom, lower) = own.split_once(',')?;
        Some((zoom.trim().parse().ok()?, lower.trim().parse().ok()?))
    });
    if let Some((zoom, lower)) = framing {
        (window.feature.speaker.zoom, window.feature.speaker.lower) = (zoom, lower);
    }

    window
        .test_live()
        .test_source(Some(game.0.clone()), Some(game.1.clone()));
    window.show_speaker();
    assert_eq!(shown(window), still, "the still picture comes first");
    let first = changes_within(window, &still).expect("a frame of the portrait");
    assert!(window.test_live().shows(var, portrait));
    let one = shown(window);
    assert_eq!(one.dimensions(), still.dimensions());
    let moved = changes_within(window, &one).expect("it moves");
    let now = test_stats();
    assert_eq!(
        (now.runs - before.runs, now.openings - before.openings),
        (1, 1)
    );

    // Where the still picture shows its wall and its fading edges, the live
    // one shows the same: the rows above the head, and the outermost pixels.
    let wall = window.feature.speaker.wall.clone();
    let above = difference(&one, &still, |_, y| y < wall.end);
    let edge = |x: u32, y: u32| x.min(y).min(224 - x).min(268 - y) < 2;
    let around = difference(&one, &still, edge);
    // And it shows the speaker where the still picture does.
    let speaker = &window.feature.speaker;
    let look = Look::of_still(&still, wall.clone(), speaker.zoom, speaker.lower);
    let behind = RgbaImage::from_raw(225, 269, look.backdrop).expect("a wall");
    let (alive, painted) = (figure(&one, &behind), figure(&still, &behind));
    eprintln!(
        "live portrait of {name}: first frame after {first:?}, it moved after {moved:?}; the \
         wall above the head differs by {above:.1} of 255 from the still picture, the edge by \
         {around:.1}; the head begins in row {} (still: {}) and reaches from column {} to {} \
         (still: {} to {})",
        alive[0], painted[0], alive[1], alive[2], painted[1], painted[2]
    );

    // The frames are written into the one bitmap that the control shows.
    let bitmap = window.form.image_bitmap_handle(var);
    let frames = window.test_live().frames;
    let begins = Instant::now();
    while window.test_live().frames < frames + 10 && begins.elapsed() < PATIENCE {
        run_for(window, Duration::from_millis(5));
        let now = window.form.image_bitmap_handle(var);
        assert_eq!(now, bitmap, "every frame in the same bitmap");
    }
    assert!(window.test_live().frames >= frames + 10, "ten more frames");

    // What the program costs while the portrait is watched and while the
    // user works in another program; these windows are small, so the memory
    // is that of the portrait.
    let measure = std::env::var("MODTOOL_LIVE_PORTRAITS_MEASURE").ok();
    let measure = measure.and_then(|seconds| seconds.parse().ok().map(Duration::from_secs));
    if let Some(long) = measure {
        let tick = |window: &mut &mut FeatureWindow| window.tick_speaker();
        let counted = |window: &mut &mut FeatureWindow| {
            let live = window.test_live();
            (live.frames, live.spent)
        };
        let drawn = Cost::of(&mut &mut *window, long, tick, counted);
        let (memory, peak) = memory_megabytes();
        test_front(Front::Another);
        run_for(window, Duration::from_millis(500));
        let unwatched = Cost::of(&mut &mut *window, long, tick, counted);
        test_front(Front::This);
        eprintln!("live portrait of {name}, watched for {long:?}: {drawn}");
        eprintln!("live portrait of {name}, another program in front for {long:?}: {unwatched}");
        eprintln!(
            "live portrait of {name}: memory {memory:.0} MB while it is drawn, \
             {memory_before:.0} MB with the window open before it, {peak:.0} MB at most"
        );
        eprintln!(
            "live portrait of {name}, the thread's start: {}",
            start_told()
        );
    }

    if let Some(folder) = std::env::var_os("MODTOOL_LIVE_PORTRAITS_PROOFS") {
        let folder = PathBuf::from(folder);
        let mut sheet = RgbaImage::new(450, 269);
        image::imageops::replace(&mut sheet, &still, 0, 0);
        image::imageops::replace(&mut sheet, &one, 225, 0);
        let name = match framing {
            Some((zoom, lower)) => format!("live_{name}_{zoom}_{lower}"),
            None => format!("live_{name}"),
        };
        let file = folder.join(format!("{name}.png"));
        sheet.save(file).expect("the proof is written");
        let mut strip = RgbaImage::new(6 * 225, 269);
        for place in 0..6 {
            run_for(window, Duration::from_millis(500));
            image::imageops::replace(&mut strip, &shown(window), place * 225, 0);
        }
        let file = folder.join(format!("{name}_moves.png"));
        strip.save(file).expect("the proof is written");
    }
    if framing.is_none() {
        assert!(above < 5.0 && around < 5.0, "the wall and the edges");
        let near = |one: u32, other: u32| one.abs_diff(other) <= 8;
        assert!(near(alive[0], painted[0]), "the top of the head");
        assert!(
            near(alive[1], painted[1]) && near(alive[2], painted[2]),
            "its sides"
        );
    }

    // A hidden picture is not drawn for, and none that the user does not
    // look at because they work in another program.
    window.form.set_visible_var(var, false);
    stands_still(window, "it is hidden");
    window.form.set_visible_var(var, true);
    moves_again(window);
    test_front(Front::Another);
    stands_still(window, "another program is in front");
    test_front(Front::This);
    moves_again(window);
    let now = test_stats();
    assert_eq!(
        (now.runs - before.runs, now.openings - before.openings),
        (1, 1),
        "all of it with the one thread and the one opened game"
    );
}

#[test]
fn the_captain_of_the_docklands_is_shown_alive() {
    let Some(game) = test_real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let mut app = docklands();
    the_speaker_is_shown_alive(app.window(), &game, "captain");
}

#[test]
fn the_researcher_is_shown_alive() {
    let Some(game) = test_real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let mut app = research();
    the_speaker_is_shown_alive(app.window(), &game, "researcher");
}

/// The user goes from the Docklands to the Research window: the thread and
/// the game that it has open are the same.
#[test]
fn the_speakers_share_the_one_worker() {
    let Some(game) = test_real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let before = test_stats();
    let mut first = docklands();
    let source = |window: &mut FeatureWindow| {
        let live = window.test_live();
        live.test_source(Some(game.0.clone()), Some(game.1.clone()));
        window.show_speaker();
    };
    source(first.window());
    let still = shown(first.window());
    changes_within(first.window(), &still).expect("the captain");
    drop(first);
    let mut second = research();
    source(second.window());
    let still = shown(second.window());
    changes_within(second.window(), &still).expect("the researcher");
    let now = test_stats();
    assert_eq!(
        (now.runs - before.runs, now.openings - before.openings),
        (1, 1)
    );
}

#[test]
fn without_a_game_the_speaker_stays_a_still_picture() {
    let _alone = alone();
    let before = test_stats();
    let stays = |window: &mut FeatureWindow| {
        let still = shown(window);
        window.test_live().test_source(None, None);
        window.show_speaker();
        run_for(window, Duration::from_millis(300));
        assert_eq!(shown(window), still);
        assert_eq!(window.test_live().frames, 0);
    };
    stays(docklands().window());
    stays(research().window());
    assert_eq!(test_stats().runs, before.runs, "no thread without a game");
}

#[test]
fn a_game_that_cannot_be_read_leaves_the_speaker_a_still_picture() {
    let _alone = alone();
    let mut app = docklands();
    let window = app.window();
    let still = shown(window);

    // A folder that looks like the game and is none.
    let game = tempfile::tempdir().expect("tempdir");
    std::fs::create_dir_all(game.path().join("maindata")).expect("maindata");
    std::fs::write(
        game.path().join("maindata").join("data0.rda"),
        b"no archive",
    )
    .expect("data0");
    let before = test_stats();
    window
        .test_live()
        .test_source(Some(game.path().to_path_buf()), None);
    window.show_speaker();
    let begins = Instant::now();
    while (test_stats().runs == before.runs || test_stats().alive) && begins.elapsed() < PATIENCE {
        run_for(window, Duration::from_millis(10));
    }
    assert_eq!(test_stats().runs, before.runs + 1, "a thread was started");
    assert!(!test_stats().alive, "and gave up by itself");
    run_for(window, Duration::from_millis(100));
    assert_eq!(shown(window), still, "the still picture is what is shown");
    assert_eq!(window.test_live().frames, 0);
    // It is not tried again.
    window.show_speaker();
    run_for(window, Duration::from_millis(300));
    assert_eq!(test_stats().runs, before.runs + 1);
    assert_eq!(shown(window), still);
}
