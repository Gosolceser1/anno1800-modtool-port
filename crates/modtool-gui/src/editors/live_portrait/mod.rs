//! The picture of a kind of residents, alive: the game's own portrait of them,
//! drawn again and again and shown in place of the still picture.
//!
//! The editor shows the still picture first and keeps it whenever this cannot
//! work: no game folder, a graphics card that is too old, a portrait that
//! cannot be read, any fault while drawing. Then one line goes to the log and
//! nothing else happens.
//!
//! One thread draws for the whole program (`worker`), and all that is heavy
//! is its own. An editor only says what it wants to see (`LivePortrait::show`)
//! and looks for a finished frame of its wish each time its loop comes round
//! (`LivePortrait::tick`); what is shared between them is in `hub`.
#![cfg_attr(not(feature = "live-portraits"), allow(dead_code))]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use image::RgbaImage;
use windows_sys::Win32::UI::WindowsAndMessaging::IsIconic;

use crate::program::resources::Resources;
use crate::ui::native::NativeForm;

mod front;
mod hub;
#[cfg(feature = "live-portraits")]
mod list;
#[cfg(test)]
pub(crate) mod measure;
mod picture;
#[cfg(feature = "live-portraits")]
mod worker;

#[cfg(test)]
pub(crate) use front::said::{Front, set as test_front, windows_says as test_windows_front};
use hub::{Found, Source};
#[cfg(test)]
pub(crate) use hub::{PARTS, test_alone, test_idle_time, test_spent, test_stats, test_thread_cost};
pub(crate) use picture::Look;

/// `MODTOOL_LIVE_PORTRAITS=0` keeps the still pictures.
pub const SWITCH_ENV: &str = "MODTOOL_LIVE_PORTRAITS";
/// The game folder to draw from, for a run that has none of its own (tests).
pub const GAME_ENV: &str = "MODTOOL_LIVE_PORTRAITS_GAME";

/// How long the program waits at its end for the thread, which is giving
/// back the game and the graphics card.
const LAST_WAIT: Duration = Duration::from_secs(3);

/// Kept by the program as long as it runs. When it is dropped, the thread
/// that draws the portraits is told to end and is waited for, so that it is
/// not cut off in the middle of the graphics driver.
pub struct EndOnExit;

impl Drop for EndOnExit {
    fn drop(&mut self) {
        hub::end(LAST_WAIT);
    }
}

/// What is on show.
struct Showing {
    var: String,
    portrait: u32,
    size: (u32, u32),
    /// The number of the wish; only frames with it are this editor's.
    number: u64,
    /// How the portrait is shown, for a wish that has to be made again.
    look: Arc<Look>,
    /// The still picture, for the day the portrait cannot be drawn.
    fallback: &'static str,
    /// Whether a frame of it has reached the control.
    arrived: bool,
}

/// The live portrait of one editor.
#[derive(Default)]
pub(crate) struct LivePortrait {
    /// Whether it was looked up if portraits can be drawn at all.
    decided: bool,
    source: Option<Source>,
    showing: Option<Showing>,
    /// The portraits that could not be drawn; they are not asked for again.
    refused: Vec<u32>,
    /// Frames put on the control, and the time that took.
    pub(crate) frames: u64,
    pub(crate) spent: Duration,
}

/// Whether the user, or who started the program, wants the portraits alive:
/// the setting `animation` of `AssetEditor.ini`, and not `MODTOOL_LIVE_PORTRAITS=0`.
fn switched_on(resources: &Resources) -> bool {
    if switched_off(std::env::var(SWITCH_ENV).ok().as_deref()) {
        return false;
    }
    let home = crate::program::paths::home(resources);
    modtool_features::settings::Settings::load(&home).is_ok_and(|load| load.settings.animation)
}

/// What `MODTOOL_LIVE_PORTRAITS` says: only "0" keeps the still pictures.
fn switched_off(value: Option<&str>) -> bool {
    value.is_some_and(|value| value.trim() == "0")
}

/// The folder of the game, if there is one to read.
fn game_folder(resources: &Resources) -> Option<PathBuf> {
    let asked = std::env::var_os(GAME_ENV).map(PathBuf::from);
    let folder = asked.unwrap_or_else(|| crate::program::paths::game_dir(resources));
    if modtool_features::settings::is_valid_game_folder(&folder) {
        return Some(folder);
    }
    // Said once, not for every editor that is opened.
    static SAID: std::sync::Once = std::sync::Once::new();
    SAID.call_once(|| {
        let folder = folder.display();
        eprintln!("warning: the portraits stay still pictures: the game is not in \"{folder}\"");
    });
    None
}

impl LivePortrait {
    /// Whether that portrait is on show in that control and a frame of it is there.
    pub(crate) fn shows(&self, var: &str, portrait: u32) -> bool {
        self.showing
            .as_ref()
            .is_some_and(|own| own.arrived && own.var == var && own.portrait == portrait)
    }

    /// Show the game's portrait `portrait` in the control `var` from now on, as
    /// `look` says for a picture of the control's size. `fallback` is the still
    /// picture that the control shows now.
    pub(crate) fn show(
        &mut self,
        form: &NativeForm,
        resources: &Resources,
        var: &str,
        (portrait, fallback): (u32, &'static str),
        look: impl FnOnce((u32, u32)) -> Option<Look>,
    ) {
        if !self.decided {
            self.decided = true;
            if cfg!(feature = "live-portraits") && switched_on(resources) {
                let assets = resources.assets.clone();
                self.source = game_folder(resources).map(|game| Source { game, assets });
            }
        }
        let Some(size) = form.control_size(var) else {
            return;
        };
        let same = |own: &Showing| own.var == var && own.portrait == portrait && own.size == size;
        if self.showing.as_ref().is_some_and(same) {
            return;
        }
        // The control shows another still picture now: what was alive in it
        // is not wanted any more, whether the new one can be drawn or not.
        self.stop();
        if self.refused.contains(&portrait) {
            return;
        }
        let Some(source) = self.source.as_ref() else {
            return;
        };
        // A look that is not made for a picture of that size shows nothing.
        let pixels = size.0 as usize * size.1 as usize * 4;
        let look = look(size).filter(|look| look.backdrop.len() == pixels);
        let Some(look) = look.map(Arc::new) else {
            return;
        };
        let Some(number) = hub::wish(source, portrait, size, look.clone()) else {
            self.refused.push(portrait);
            return;
        };
        self.showing = Some(Showing {
            var: var.to_owned(),
            portrait,
            size,
            number,
            look,
            fallback,
            arrived: false,
        });
    }

    /// Show no portrait any more.
    pub(crate) fn stop(&mut self) {
        if let Some(gone) = self.showing.take() {
            hub::withdraw(gone.number);
        }
    }

    /// Once each time the editor's loop comes round: put the newest frame on
    /// the control. Gives the still picture to show again when the portrait
    /// cannot be drawn after all.
    pub(crate) fn tick(&mut self, form: &NativeForm) -> Option<&'static str> {
        let showing = self.showing.as_mut()?;
        // Nobody sees the picture of a hidden or minimised window, and a user
        // who works in another program does not look at this one.
        let visible = form.is_visible_var(&showing.var);
        let minimised = unsafe { IsIconic(form.hwnd) } != 0;
        let seen = front::is_watched(visible, minimised);
        match hub::look(showing.number, seen) {
            Found::Nothing => None,
            Found::Frame(pixels) => {
                let (width, height) = showing.size;
                if let Some(picture) = RgbaImage::from_raw(width, height, pixels) {
                    let begins = Instant::now();
                    showing.arrived |= form.update_image_rgba(&showing.var, picture);
                    self.spent += begins.elapsed();
                    self.frames += 1;
                }
                None
            }
            Found::Forgotten => {
                // The editor that made its wish after this one has closed,
                // and this one is still open: its picture is wanted again.
                let source = self.source.as_ref()?;
                let (portrait, look) = (showing.portrait, showing.look.clone());
                match hub::wish(source, portrait, showing.size, look) {
                    Some(number) => showing.number = number,
                    None => return self.give_up(),
                }
                None
            }
            Found::Failed => self.give_up(),
        }
    }

    /// The portrait on show cannot be drawn: it is not asked for again, and
    /// its still picture is what the control is to show.
    fn give_up(&mut self) -> Option<&'static str> {
        let gone = self.showing.take()?;
        self.refused.push(gone.portrait);
        Some(gone.fallback)
    }
}

/// The folder of the game and its unpacked assets.xml, if the tests were
/// given both: `MODTOOL_LIVE_PORTRAITS_GAME` and `MODTOOL_ASSETS_XML`.
#[cfg(test)]
pub(crate) fn test_real_game() -> Option<(PathBuf, PathBuf)> {
    let game = std::env::var_os(GAME_ENV).map(PathBuf::from)?;
    let assets = std::env::var_os("MODTOOL_ASSETS_XML").map(PathBuf::from)?;
    modtool_features::settings::is_valid_game_folder(&game).then_some((game, assets))
}

/// For the tests.
#[cfg(test)]
impl LivePortrait {
    /// Decide here, not by settings and environment, where the game is; `None`
    /// is a program that has none.
    pub(crate) fn test_source(&mut self, game: Option<PathBuf>, assets: Option<PathBuf>) {
        self.stop();
        self.decided = true;
        self.refused.clear();
        self.source = game.map(|game| Source { game, assets });
    }
}

impl Drop for LivePortrait {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_zero_switches_the_portraits_off() {
        assert!(switched_off(Some("0")) && switched_off(Some(" 0 ")));
        assert!(!switched_off(None) && !switched_off(Some("1")) && !switched_off(Some("")));
    }

    #[test]
    fn nothing_is_wanted_before_a_portrait_is_shown() {
        let live = LivePortrait::default();
        assert!(live.showing.is_none() && live.source.is_none());
        assert!(!live.shows("$BTPARTIMG", 101_825));
    }

    fn source(game: &str) -> Source {
        Source {
            game: PathBuf::from(game),
            assets: None,
        }
    }

    /// Two editors, as when one closes while the next one opens. Nobody looks
    /// at a picture here, so no thread is started.
    #[test]
    fn the_newest_wish_counts_and_an_older_one_takes_nothing_from_it() {
        let _alone = test_alone();
        let before = test_stats().runs;
        let look = || Arc::new(Look::before(RgbaImage::new(1, 1)));
        let game = source("no game");
        let older = hub::wish(&game, 1, (1, 1), look()).expect("a wish");
        let newer = hub::wish(&game, 2, (1, 1), look()).expect("a wish");
        assert!(newer > older);
        assert!(matches!(hub::look(older, false), Found::Nothing));
        assert!(matches!(hub::look(newer, false), Found::Nothing));
        // The older editor closes: the newer one's wish stays.
        hub::withdraw(older);
        assert!(matches!(hub::look(newer, false), Found::Nothing));
        // The newer one closes: an editor that is still there learns that
        // nothing is wanted, and can wish again.
        hub::withdraw(newer);
        assert!(matches!(hub::look(older, false), Found::Forgotten));
        assert_eq!(test_stats().runs, before, "nobody looked: no thread");
    }
}
