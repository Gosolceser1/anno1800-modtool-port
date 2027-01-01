//! The live portrait of the participant in the running editor, and the one
//! worker that all editors share.
//!
//! The tests with the game need `MODTOOL_ASSETS_XML` (its unpacked assets.xml)
//! and `MODTOOL_LIVE_PORTRAITS_GAME` (its folder, which is only read).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use image::RgbaImage;

use super::tests::{building_fixture, load_building_app, real_factory_app};
use super::*;
use crate::editors::live_portrait::measure::{
    cycles_a_second, memory_megabytes, process_cycles, process_seconds, this_thread, thread_cycles,
};
use crate::editors::live_portrait::{
    EndOnExit, Front, GAME_ENV, PARTS, test_alone as alone, test_front, test_idle_time, test_spent,
    test_stats, test_thread_cost, test_windows_front,
};

const VAR: &str = "$BTPARTIMG";
/// Three kinds of residents from three parts of the world.
const FARMER: usize = 0;
const EXPLORER: usize = 7;
const ELDER: usize = 10;
/// How long a portrait is waited for. The first one is there after 1 to 1.5
/// seconds and the next ones after 0.1 (the tests print what it took); a
/// computer that is busy with other work was seen to need 14 seconds.
const PATIENCE: Duration = Duration::from_secs(60);

/// The picture that the control shows.
fn shown(app: &BuildingApp) -> RgbaImage {
    let handle = app.test_form().image_bitmap_handle(VAR).expect("a picture");
    crate::ui::pictures::pixels(handle as _).expect("its pixels")
}

/// Let the loops of these editors come round for `long`, as they do while
/// they are open.
fn run_all(apps: &[&BuildingApp], long: Duration) {
    let begins = Instant::now();
    while begins.elapsed() < long {
        apps.iter().for_each(|app| app.test_tick_portrait());
        crate::ui::native::pump_messages(5);
    }
}

fn run_for(app: &BuildingApp, long: Duration) {
    run_all(&[app], long);
}

/// Run the loop until the control shows another picture than `before`; how
/// long that took.
fn changes_within(app: &BuildingApp, before: &RgbaImage, limit: Duration) -> Option<Duration> {
    let begins = Instant::now();
    while begins.elapsed() < limit {
        run_for(app, Duration::from_millis(10));
        if shown(app) != *before {
            return Some(begins.elapsed());
        }
    }
    None
}

/// Run the loop until a frame of that participant's portrait is on show.
fn arrives_within(app: &BuildingApp, index: usize, limit: Duration) -> Option<Duration> {
    let portrait = PARTICIPANTS[index].portrait.value();
    let begins = Instant::now();
    while begins.elapsed() < limit {
        run_for(app, Duration::from_millis(10));
        if app.test_live().shows(VAR, portrait) {
            return Some(begins.elapsed());
        }
    }
    None
}

/// Wait, with the loop of `app` running if there is one, until the worker is
/// gone; how long that took.
fn worker_ends_within(app: Option<&BuildingApp>, limit: Duration) -> Option<Duration> {
    let begins = Instant::now();
    while begins.elapsed() < limit {
        if !test_stats().alive {
            return Some(begins.elapsed());
        }
        match app {
            Some(app) => run_for(app, Duration::from_millis(10)),
            None => std::thread::sleep(Duration::from_millis(10)),
        }
    }
    None
}

/// The still picture of a participant, as the editor shows it without a game.
fn still_picture(app: &mut BuildingApp, index: usize) -> RgbaImage {
    app.test_live().test_source(None, None);
    app.test_select_participant(index);
    shown(app)
}

/// What a stretch of the editor's own loop cost.
struct Cost {
    /// The whole process in percent of one processor: by the processor's
    /// count of cycles, and as Windows counts seconds.
    process: (f64, f64),
    /// Of that, by cycles: the thread that draws and the editor's own.
    worker: f64,
    editor: f64,
    /// Frames put on the control in a second.
    frames: f64,
    /// Milliseconds of a frame on the thread that draws, for each of `PARTS`.
    parts: [f64; 4],
    /// Milliseconds that the editor needed to put a frame on the control.
    put: f64,
}

/// Run the editor's own loop for `long` and say what it cost.
fn cost_of(app: &BuildingApp, long: Duration) -> Cost {
    let rate = cycles_a_second();
    let counted = |app: &BuildingApp| {
        let live = app.test_live();
        (live.frames, live.spent)
    };
    let worker = || test_thread_cost().map_or(0, |cost| cost.1);
    let before = (process_cycles(), process_seconds(), worker());
    let (own, put, spent) = (thread_cycles(this_thread()), counted(app), test_spent());
    let begins = Instant::now();
    while begins.elapsed() < long {
        app.test_tick_portrait();
        crate::ui::native::pump_messages(15);
    }
    let took = begins.elapsed().as_secs_f64();
    let percent = |cycles: u64| cycles as f64 / rate * 100.0 / took;
    let frames = counted(app).0 - put.0;
    let drawn = (test_spent()[4] - spent[4]).max(1) as f64;
    Cost {
        process: (
            percent(process_cycles() - before.0),
            (process_seconds() - before.1) * 100.0 / took,
        ),
        worker: percent(worker().saturating_sub(before.2)),
        editor: percent(thread_cycles(this_thread()) - own),
        frames: frames as f64 / took,
        parts: [0, 1, 2, 3].map(|part| (test_spent()[part] - spent[part]) as f64 / 1e6 / drawn),
        put: (counted(app).1 - put.1).as_secs_f64() * 1000.0 / frames.max(1) as f64,
    }
}

impl std::fmt::Display for Cost {
    fn fmt(&self, text: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Cost {
            process,
            worker,
            editor,
            frames,
            parts,
            put,
        } = self;
        write!(
            text,
            "{:.2} % of one processor ({:.2} % as Windows counts it): {worker:.2} % the thread \
             that draws, {editor:.2} % the editor's thread, {:.2} % other threads; {frames:.1} \
             frames a second",
            process.0,
            process.1,
            process.0 - worker - editor
        )?;
        if *frames > 0.0 {
            write!(text, "; a frame took")?;
            for (part, took) in PARTS.iter().zip(parts) {
                write!(text, " {took:.3} ms for {part},")?;
            }
            write!(text, " and {put:.3} ms to put it on the control")?;
        }
        Ok(())
    }
}

/// How many frames the editor has put on the control.
fn frames_of(app: &BuildingApp) -> u64 {
    app.test_live().frames
}

/// The folder of the game and its unpacked assets.xml, if the test was given both.
fn real_game() -> Option<(PathBuf, PathBuf)> {
    let game = std::env::var_os(GAME_ENV).map(PathBuf::from)?;
    let assets = std::env::var_os("MODTOOL_ASSETS_XML").map(PathBuf::from)?;
    modtool_features::settings::is_valid_game_folder(&game).then_some((game, assets))
}

/// An editor with a factory of the game, which draws its portraits from the game.
fn real_editor((game, assets): &(PathBuf, PathBuf)) -> BuildingApp {
    let app = real_factory_app("1010284").expect("a factory of the game");
    app.test_live()
        .test_source(Some(game.clone()), Some(assets.clone()));
    app
}

#[test]
fn the_participant_is_shown_alive() {
    let Some(game) = real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let mut app = real_factory_app("1010284").expect("a factory of the game");
    let stills = [FARMER, EXPLORER, ELDER].map(|index| still_picture(&mut app, index));
    // What the program costs with the portrait alive and with the still one:
    // `MODTOOL_LIVE_PORTRAITS_MEASURE` is the seconds to watch each.
    let measure = std::env::var("MODTOOL_LIVE_PORTRAITS_MEASURE").ok();
    let measure = measure.and_then(|seconds| seconds.parse().ok().map(Duration::from_secs));
    let memory_before = memory_megabytes().0;

    app.test_live()
        .test_source(Some(game.0.clone()), Some(game.1.clone()));
    app.test_select_participant(FARMER);
    assert_eq!(shown(&app), stills[0], "the still picture comes first");
    // The first one opens the game and the graphics card as well.
    let first = changes_within(&app, &stills[0], PATIENCE);
    let seen = app.test_form().is_visible_var(VAR);
    let first = first.unwrap_or_else(|| panic!("no frame within {PATIENCE:?} (seen: {seen})"));
    assert!(
        app.test_live()
            .shows(VAR, PARTICIPANTS[FARMER].portrait.value())
    );

    let one = shown(&app);
    run_for(&app, Duration::from_millis(500));
    let moved = changes_within(&app, &one, PATIENCE).expect("it moves");
    let other = shown(&app);
    assert_eq!(one.dimensions(), stills[0].dimensions());

    // The frames are written into the one bitmap that the control shows: a
    // new bitmap for each of them was most of what a frame cost the editor.
    let bitmap = || app.test_form().image_bitmap_handle(VAR);
    let (first_bitmap, frames) = (bitmap(), frames_of(&app));
    let begins = Instant::now();
    while frames_of(&app) < frames + 10 && begins.elapsed() < PATIENCE {
        app.test_tick_portrait();
        crate::ui::native::pump_messages(5);
        assert_eq!(bitmap(), first_bitmap, "every frame in the same bitmap");
    }
    assert!(frames_of(&app) >= frames + 10, "ten more frames");
    assert_ne!(shown(&app), other, "and the picture is another one");

    let mut last = other;
    let mut took = Vec::new();
    for (index, still) in [(EXPLORER, &stills[1]), (ELDER, &stills[2])] {
        app.test_select_participant(index);
        let arrived = arrives_within(&app, index, PATIENCE);
        took.push(arrived.expect("the next portrait"));
        let now = shown(&app);
        assert_ne!(now, last, "another participant, another picture");
        assert_ne!(now, *still, "and not its still picture");
        last = now;
    }

    if let Some(long) = measure {
        let drawn = cost_of(&app, long);
        let (memory, peak) = memory_megabytes();
        // The user works in another program: nothing is drawn, the game
        // stays open.
        test_front(Front::Another);
        run_for(&app, Duration::from_millis(500));
        let unwatched = cost_of(&app, long);
        test_front(Front::This);
        eprintln!("live portrait, watched for {long:?}: {drawn}");
        eprintln!("live portrait, another program in front for {long:?}: {unwatched}");
        eprintln!(
            "live portrait: memory {memory:.0} MB while it is drawn, {memory_before:.0} MB with \
             the editor open before it, {peak:.0} MB at most"
        );
    }

    // Six frames from the control itself, 0.3 seconds apart, side by side.
    if let Some(file) = std::env::var_os("MODTOOL_LIVE_PORTRAITS_PROOF") {
        app.test_select_participant(FARMER);
        arrives_within(&app, FARMER, PATIENCE).expect("the farmer again");
        let (width, height) = last.dimensions();
        let mut sheet = RgbaImage::new(width * 6, height);
        for frame in 0..6 {
            image::imageops::replace(&mut sheet, &shown(&app), i64::from(frame * width), 0);
            run_for(&app, Duration::from_millis(300));
        }
        sheet
            .save(PathBuf::from(file))
            .expect("the proof is written");
    }

    // A hidden control is not drawn for.
    let (frames, spent) = {
        let live = app.test_live();
        (live.frames, live.spent)
    };
    app.test_form().set_visible_var(VAR, false);
    // The frame that was being drawn may still come.
    run_for(&app, Duration::from_secs(2));
    let hidden = frames_of(&app);
    run_for(&app, Duration::from_secs(1));
    assert_eq!(frames_of(&app), hidden, "no frame while nobody sees it");
    app.test_form().set_visible_var(VAR, true);
    let begins = Instant::now();
    while frames_of(&app) == hidden && begins.elapsed() < PATIENCE {
        run_for(&app, Duration::from_millis(10));
    }
    assert!(frames_of(&app) > hidden, "and frames again when it is back");

    eprintln!(
        "live portrait: first frame after {first:?}, the next portraits after {took:?}, it moved \
         after {moved:?}; {frames} \
         frames put on the control in {:.3} ms each",
        spent.as_secs_f64() * 1000.0 / frames.max(1) as f64
    );
    assert!(test_stats().alive, "it draws as long as the editor is open");
    let closes = Instant::now();
    drop(app);
    eprintln!("live portrait: the editor closed in {:?}", closes.elapsed());
}

/// The user goes from one editor to the next: the one before is closed, the
/// next one opens.
#[test]
fn the_next_editor_gets_its_first_frame_without_the_game_being_opened_again() {
    let Some(game) = real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let before = test_stats();
    let mut first = real_editor(&game);
    first.test_select_participant(FARMER);
    let took_first = arrives_within(&first, FARMER, PATIENCE).expect("the first editor's frame");
    let opened = test_stats();
    drop(first);

    let mut second = real_editor(&game);
    second.test_select_participant(EXPLORER);
    let took_second =
        arrives_within(&second, EXPLORER, PATIENCE).expect("the second editor's frame");
    let now = test_stats();
    eprintln!(
        "live portrait: the first frame of the first editor after {took_first:?}, of the second \
         after {took_second:?}; threads started: {}, games opened: {}",
        now.runs - before.runs,
        now.openings - before.openings
    );
    assert_eq!(
        (opened.runs - before.runs, opened.openings - before.openings),
        (1, 1),
        "the first wish starts the worker, which opens the game once"
    );
    assert_eq!(
        (now.runs, now.openings),
        (opened.runs, opened.openings),
        "the second editor shares the worker and the game it has open"
    );
    let one = shown(&second);
    assert!(
        changes_within(&second, &one, PATIENCE).is_some(),
        "it moves"
    );
}

/// While one editor closes and the next one opens, both are there.
#[test]
fn the_newest_wish_wins_and_no_editor_shows_a_frame_of_another() {
    let Some(game) = real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let mut first = real_editor(&game);
    first.test_select_participant(FARMER);
    arrives_within(&first, FARMER, PATIENCE).expect("the first editor's frame");
    let opened = test_stats();

    let mut second = real_editor(&game);
    second.test_select_participant(EXPLORER);
    let begins = Instant::now();
    let explorer = PARTICIPANTS[EXPLORER].portrait.value();
    while !second.test_live().shows(VAR, explorer) && begins.elapsed() < PATIENCE {
        run_all(&[&first, &second], Duration::from_millis(10));
    }
    assert!(second.test_live().shows(VAR, explorer), "the second one");
    // The first editor's picture stands still from the moment of the second
    // wish: every frame since then is the second editor's.
    let (stood, frames) = (shown(&first), frames_of(&first));
    let moving = (shown(&second), frames_of(&second));
    run_all(&[&first, &second], Duration::from_secs(1));
    assert_eq!(frames_of(&first), frames, "no frame for the older wish");
    assert_eq!(shown(&first), stood, "its picture stands still");
    assert!(frames_of(&second) > moving.1 && shown(&second) != moving.0);
    assert_ne!(shown(&first), shown(&second));

    // The older editor closes last, as the program does it: the newer one
    // loses nothing by that.
    drop(first);
    let one = shown(&second);
    assert!(
        changes_within(&second, &one, PATIENCE).is_some(),
        "the end of the older editor takes nothing from the newer one"
    );

    // And when the newer one closes while the older one is still open, the
    // older one's picture is alive again.
    let mut first = real_editor(&game);
    first.test_select_participant(ELDER);
    arrives_within(&first, ELDER, PATIENCE).expect("the third editor's frame");
    let frames = frames_of(&second);
    drop(first);
    let begins = Instant::now();
    while frames_of(&second) == frames && begins.elapsed() < PATIENCE {
        run_for(&second, Duration::from_millis(10));
    }
    assert!(
        frames_of(&second) > frames,
        "the one that is left moves again"
    );
    let now = test_stats();
    assert_eq!(
        (now.runs, now.openings),
        (opened.runs, opened.openings),
        "all of them shared one worker and one opened game"
    );
}

#[test]
fn the_worker_ends_when_nobody_wants_a_portrait_and_the_next_wish_starts_it_again() {
    let Some(game) = real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let idle = Duration::from_millis(1500);
    test_idle_time(idle);
    let mut app = real_editor(&game);
    let memory_before = memory_megabytes().0;
    app.test_select_participant(FARMER);
    arrives_within(&app, FARMER, PATIENCE).expect("a frame");
    let busy = test_stats();
    assert!(busy.alive);
    // As long as it is looked at, it stays.
    run_for(&app, idle * 2);
    assert!(test_stats().alive, "it draws for as long as it is watched");
    let memory_with = memory_megabytes().0;

    // An object without residents is loaded: nothing is wanted any more.
    app.test_live().stop();
    run_for(&app, idle / 3);
    assert!(test_stats().alive, "not before its time");
    let gone = worker_ends_within(Some(&app), PATIENCE).expect("the worker ends by itself");
    let memory_after = memory_megabytes().0;
    eprintln!(
        "live portrait: with an idle time of {idle:?} the worker was gone {gone:?} after a third \
         of it; memory {memory_before:.0} MB with the editor open, {memory_with:.0} MB with the \
         worker, {memory_after:.0} MB after it"
    );

    // The next wish starts it again.
    app.test_select_participant(EXPLORER);
    let again = arrives_within(&app, EXPLORER, PATIENCE).expect("a frame of the new worker");
    let now = test_stats();
    assert!(now.alive);
    assert_eq!(
        (now.runs - busy.runs, now.openings - busy.openings),
        (1, 1),
        "one new thread, which opened the game again"
    );
    eprintln!(
        "live portrait: the first frame of the worker that was started again after {again:?}"
    );

    // A picture that nobody sees for that long is not wanted either; the
    // worker comes back when it is seen again, with the same wish.
    app.test_form().set_visible_var(VAR, false);
    worker_ends_within(Some(&app), PATIENCE).expect("the worker ends while nobody looks");
    let frames = frames_of(&app);
    app.test_form().set_visible_var(VAR, true);
    let begins = Instant::now();
    while frames_of(&app) == frames && begins.elapsed() < PATIENCE {
        run_for(&app, Duration::from_millis(10));
    }
    assert!(
        frames_of(&app) > frames,
        "frames again when it is looked at"
    );
    assert_eq!(test_stats().runs - now.runs, 1);
}

/// The desktop of the tests is never the one that the user sees, so the tests
/// say which program is in front. What Windows itself says there is printed.
#[test]
fn the_portrait_stands_still_while_the_user_works_in_another_program() {
    let Some(game) = real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let mut app = real_editor(&game);
    app.test_select_participant(FARMER);
    arrives_within(&app, FARMER, PATIENCE).expect("a frame");
    let opened = test_stats();
    assert_eq!(
        opened.priority,
        Some(windows_sys::Win32::System::Threading::THREAD_PRIORITY_BELOW_NORMAL),
        "the thread that draws gives way to everything else"
    );

    // Frames while nobody looks, and frames again afterwards.
    let stands_still = |app: &BuildingApp, why: &str| {
        // The frame that was being drawn may still come.
        run_for(app, Duration::from_secs(2));
        let (frames, picture) = (frames_of(app), shown(app));
        run_for(app, Duration::from_secs(1));
        assert_eq!(frames_of(app), frames, "no frame while {why}");
        assert_eq!(shown(app), picture, "the last frame stays");
    };
    let moves_again = |app: &BuildingApp| {
        let frames = frames_of(app);
        let begins = Instant::now();
        while frames_of(app) == frames && begins.elapsed() < PATIENCE {
            run_for(app, Duration::from_millis(10));
        }
        assert!(frames_of(app) > frames, "frames again");
    };
    test_front(Front::Another);
    stands_still(&app, "another program is in front");
    assert!(test_stats().alive, "the thread sleeps and keeps the game");
    test_front(Front::This);
    moves_again(&app);

    // What Windows says here, where no window of the test can be in front.
    let (front, own) = test_windows_front();
    eprintln!(
        "live portrait: Windows names process {front:?} as the one in front; the test is {own}"
    );
    if front != Some(own) {
        test_front(Front::Windows);
        stands_still(&app, "Windows says that this program is not in front");
        test_front(Front::This);
        moves_again(&app);
    }
    let now = test_stats();
    assert_eq!(
        (now.runs, now.openings),
        (opened.runs, opened.openings),
        "all of it with the one thread and the one opened game"
    );
}

#[test]
fn the_worker_ends_when_the_program_ends() {
    let Some(game) = real_game() else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let _alone = alone();
    let mut app = real_editor(&game);
    app.test_select_participant(FARMER);
    arrives_within(&app, FARMER, PATIENCE).expect("a frame");
    assert!(test_stats().alive);
    // The program's last editor closes, then the program lets go of this.
    drop(app);
    assert!(test_stats().alive, "it waits for the next editor");
    let ends = Instant::now();
    drop(EndOnExit);
    let ended = ends.elapsed();
    assert!(!test_stats().alive, "the program has waited for the worker");
    eprintln!("live portrait: the end of the program waited {ended:?} for the worker");

    // A program that is run again in the same process draws again.
    let mut app = real_editor(&game);
    app.test_select_participant(EXPLORER);
    arrives_within(&app, EXPLORER, PATIENCE).expect("a frame after the end");
}

#[test]
fn without_a_game_the_still_picture_stays() {
    let _alone = alone();
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    let before = test_stats();
    let still = still_picture(&mut app, FARMER);
    run_for(&app, Duration::from_millis(300));
    assert_eq!(shown(&app), still);
    assert_eq!(test_stats().runs, before.runs, "no thread without a game");
    assert_eq!(app.test_live().frames, 0);
}

#[test]
fn a_game_that_cannot_be_read_leaves_the_still_picture() {
    let _alone = alone();
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    let still = still_picture(&mut app, FARMER);

    // A folder that looks like the game and is none.
    let game = tempfile::tempdir().expect("tempdir");
    fs::create_dir_all(game.path().join("maindata")).expect("maindata");
    fs::write(
        game.path().join("maindata").join("data0.rda"),
        b"no archive",
    )
    .expect("data0");
    let before = test_stats();
    app.test_live()
        .test_source(Some(game.path().to_path_buf()), None);
    app.test_select_participant(FARMER);
    let begins = Instant::now();
    while test_stats().runs == before.runs && begins.elapsed() < PATIENCE {
        run_for(&app, Duration::from_millis(10));
    }
    assert_eq!(test_stats().runs, before.runs + 1, "a thread was started");
    worker_ends_within(Some(&app), PATIENCE).expect("the thread gives up by itself");
    run_for(&app, Duration::from_millis(100));
    assert_eq!(shown(&app), still, "the still picture is what is shown");
    assert_eq!(app.test_live().frames, 0);

    // It is not tried again, and the editor goes on as ever.
    app.test_select_participant(EXPLORER);
    run_for(&app, Duration::from_millis(300));
    assert!(
        !app.test_live()
            .shows(VAR, PARTICIPANTS[EXPLORER].portrait.value())
    );
    assert_eq!(test_stats().runs, before.runs + 1, "it is not tried again");
    assert_eq!(
        app.test_model().expect("model").participant_index,
        Some(EXPLORER)
    );

    // Nor by the next editor: the same folder is not opened a second time.
    let mut next = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    next.test_live()
        .test_source(Some(game.path().to_path_buf()), None);
    let before = test_stats().runs;
    next.test_select_participant(FARMER);
    run_for(&next, Duration::from_millis(300));
    assert_eq!(test_stats().runs, before, "nor by the next editor");
    assert_eq!(shown(&next), still);
}
