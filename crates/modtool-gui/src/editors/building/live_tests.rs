//! The live portrait of the participant in the running editor.
//!
//! The test with the game needs `MODTOOL_ASSETS_XML` (its unpacked assets.xml)
//! and `MODTOOL_LIVE_PORTRAITS_GAME` (its folder, which is only read).

use std::path::PathBuf;
use std::time::{Duration, Instant};

use image::RgbaImage;

use super::tests::{building_fixture, load_building_app, real_factory_app};
use super::*;
use crate::editors::live_portrait::GAME_ENV;

const VAR: &str = "$BTPARTIMG";
/// Three kinds of residents from three parts of the world.
const FARMER: usize = 0;
const EXPLORER: usize = 7;
const ELDER: usize = 10;
/// How long a portrait is waited for. The first one is there after 1 to 1.5
/// seconds and the next ones after 0.1 (the test prints what it took); a
/// computer that is busy with other work was seen to need 14 seconds.
const PATIENCE: Duration = Duration::from_secs(60);

/// The picture that the control shows.
fn shown(app: &BuildingApp) -> RgbaImage {
    let handle = app.test_form().image_bitmap_handle(VAR).expect("a picture");
    crate::ui::pictures::pixels(handle as _).expect("its pixels")
}

/// Let the editor's loop come round for `long`, as it does while it is open.
fn run_for(app: &BuildingApp, long: Duration) {
    let begins = Instant::now();
    while begins.elapsed() < long {
        app.test_tick_portrait();
        crate::ui::native::pump_messages(5);
    }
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

/// The still picture of a participant, as the editor shows it without a game.
fn still_picture(app: &mut BuildingApp, index: usize) -> RgbaImage {
    app.test_live().test_source(None, None);
    app.test_select_participant(index);
    shown(app)
}

/// The seconds of processor time that this process has used so far.
fn processor_seconds() -> f64 {
    use windows_sys::Win32::Foundation::FILETIME;
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let mut times = [FILETIME::default(); 4];
    let [made, ended, kernel, user] = &mut times;
    unsafe { GetProcessTimes(GetCurrentProcess(), made, ended, kernel, user) };
    let ticks =
        |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    (ticks(times[2]) + ticks(times[3])) as f64 / 1e7
}

/// The megabytes of this process that are in memory now.
fn memory_megabytes() -> f64 {
    #[repr(C)]
    #[derive(Default)]
    struct Counters {
        size: u32,
        faults: u32,
        peak_working_set: usize,
        working_set: usize,
        rest: [usize; 6],
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn K32GetProcessMemoryInfo(
            process: windows_sys::Win32::Foundation::HANDLE,
            counters: *mut Counters,
            size: u32,
        ) -> i32;
    }
    let mut own = Counters {
        size: size_of::<Counters>() as u32,
        ..Counters::default()
    };
    let process = unsafe { windows_sys::Win32::System::Threading::GetCurrentProcess() };
    unsafe { K32GetProcessMemoryInfo(process, &mut own, own.size) };
    own.working_set as f64 / 1_048_576.0
}

/// The editor's own loop for `long`; the share of one processor that the
/// whole process used meanwhile, in percent.
fn processor_share(app: &BuildingApp, long: Duration) -> f64 {
    let (begins, used) = (Instant::now(), processor_seconds());
    while begins.elapsed() < long {
        app.test_tick_portrait();
        crate::ui::native::pump_messages(15);
    }
    (processor_seconds() - used) * 100.0 / begins.elapsed().as_secs_f64()
}

/// How many frames the editor has put on the control.
fn frames_of(app: &BuildingApp) -> u64 {
    app.test_live().frames
}

fn real_game() -> Option<PathBuf> {
    let game = std::env::var_os(GAME_ENV).map(PathBuf::from)?;
    modtool_features::settings::is_valid_game_folder(&game).then_some(game)
}

#[test]
fn the_participant_is_shown_alive_and_the_thread_ends_with_the_editor() {
    let (Some(game), Some(assets)) = (real_game(), std::env::var_os("MODTOOL_ASSETS_XML")) else {
        eprintln!("SKIP: {GAME_ENV} and MODTOOL_ASSETS_XML name no game");
        return;
    };
    let mut app = real_factory_app("1010284").expect("a factory of the game");
    let stills = [FARMER, EXPLORER, ELDER].map(|index| still_picture(&mut app, index));
    // What the program costs with the portrait alive and with the still one:
    // `MODTOOL_LIVE_PORTRAITS_MEASURE` is the seconds to watch each.
    let measure = std::env::var("MODTOOL_LIVE_PORTRAITS_MEASURE").ok();
    let measure = measure.and_then(|seconds| seconds.parse().ok().map(Duration::from_secs));
    let memory_before = memory_megabytes();

    app.test_live()
        .test_source(Some(game), Some(PathBuf::from(assets)));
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
        let counted = |app: &BuildingApp| {
            let live = app.test_live();
            (live.frames, live.spent)
        };
        let (frames, spent) = counted(&app);
        let share = processor_share(&app, long);
        let (drawn, took) = (counted(&app).0 - frames, counted(&app).1 - spent);
        let memory = memory_megabytes();
        // The same editor with the control hidden: nothing is drawn, the
        // game stays open.
        app.test_form().set_visible_var(VAR, false);
        run_for(&app, Duration::from_millis(500));
        let still_share = processor_share(&app, long);
        app.test_form().set_visible_var(VAR, true);
        eprintln!(
            "live portrait, measured for {long:?}: {share:.2} % of one processor with it, \
             {still_share:.2} % while it is not drawn; {:.1} frames a second, {:.3} ms to put \
             one on the control; memory {memory:.0} MB with it, {memory_before:.0} MB before",
            drawn as f64 / long.as_secs_f64(),
            took.as_secs_f64() * 1000.0 / drawn.max(1) as f64,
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
    let over = app.test_live().test_thread().expect("a thread was started");
    assert!(!over(), "it draws as long as the editor is open");
    let closes = Instant::now();
    drop(app);
    let closed = closes.elapsed();
    while !over() && closes.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(over(), "the thread ends when the editor closes");
    eprintln!(
        "live portrait: the editor closed in {closed:?}, the thread was gone after {:?}",
        closes.elapsed()
    );
}

#[test]
fn without_a_game_the_still_picture_stays() {
    let fixture = building_fixture();
    let mut app = load_building_app(&fixture, BuildingKind::Farm, "1010262");
    let still = still_picture(&mut app, FARMER);
    run_for(&app, Duration::from_millis(300));
    assert_eq!(shown(&app), still);
    assert!(
        app.test_live().test_thread().is_none(),
        "no thread without a game"
    );
    assert_eq!(app.test_live().frames, 0);
}

#[test]
fn a_game_that_cannot_be_read_leaves_the_still_picture() {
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
    app.test_live()
        .test_source(Some(game.path().to_path_buf()), None);
    app.test_select_participant(FARMER);
    let over = app.test_live().test_thread().expect("a thread was started");
    let begins = Instant::now();
    // It has its turn only after the thread of another test that runs now.
    while !over() && begins.elapsed() < 3 * PATIENCE {
        run_for(&app, Duration::from_millis(10));
    }
    assert!(over(), "the thread gives up by itself");
    run_for(&app, Duration::from_millis(100));
    assert_eq!(shown(&app), still, "the still picture is what is shown");
    assert_eq!(app.test_live().frames, 0);

    // It is not tried again, and the editor goes on as ever.
    app.test_select_participant(EXPLORER);
    run_for(&app, Duration::from_millis(100));
    assert!(
        !app.test_live()
            .shows(VAR, PARTICIPANTS[EXPLORER].portrait.value())
    );
    assert_eq!(
        app.test_model().expect("model").participant_index,
        Some(EXPLORER)
    );
}
