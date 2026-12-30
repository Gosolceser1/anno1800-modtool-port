//! The trigger panel of the editors (`CREATETRIGGERGUI` 66624): showing and
//! reading its controls and what they do when used (`HANDLETRIGGERRADIO`
//! 57322, `CHECKTRIGGERRADIO` 52188).

use std::cell::Cell;

use crate::data::loader::LoadedCatalog;
use crate::data::texts::GameTexts;
use crate::editors::object_picks::{PickerSeam, pick_quick};
use crate::editors::trigger_output::{AssetPoolScope, TriggerTargetKind, trigger_target_vars};
use crate::editors::trigger_state::{TriggerMode, TriggerState, TriggerTarget};
use crate::program::resources::Resources;
use crate::ui::form::Lang;
use crate::ui::native::NativeForm;
use crate::windows::quickload::QuickRequest;

const TRIGGER_POPULATION_FILTER: &str = "_lPopulation";
/// 52263, 52281
const TRIGGER_OBJECT_FILTER: &str = "_tFarmsAll;_tFactoriesAll;_tPublicAll;_bMonument;_sShipsAll;_tFarmsMods;_tFactoriesMods;_sShipsMods;_tPublicMods";

thread_local! {
    /// `$G_BIND_TRIGGERS`: stays as chosen until the program ends.
    static BOUND: Cell<bool> = const { Cell::new(false) };
}

/// Whether "unhide" and "unlock" are changed together.
pub(crate) fn bound() -> bool {
    BOUND.with(Cell::get)
}

const RADIOS: [(&str, TriggerMode); 4] = [
    ("$CTRIGGERTRUE", TriggerMode::Always),
    ("$CTRIGGERPOPULATION", TriggerMode::Population),
    ("$CTRIGGEROBJECT", TriggerMode::Objects),
    ("$CTRIGGERUNLOCK", TriggerMode::Unlock),
];

const KINDS: [TriggerTargetKind; 4] = [
    TriggerTargetKind::UnhidePopulation,
    TriggerTargetKind::UnlockPopulation,
    TriggerTargetKind::UnhideObject,
    TriggerTargetKind::UnlockObject,
];

fn target_mut(state: &mut TriggerState, kind: TriggerTargetKind) -> &mut TriggerTarget {
    match kind {
        TriggerTargetKind::UnhidePopulation => &mut state.unhide_population,
        TriggerTargetKind::UnlockPopulation => &mut state.unlock_population,
        TriggerTargetKind::UnhideObject => &mut state.unhide_object,
        TriggerTargetKind::UnlockObject => &mut state.unlock_object,
    }
}

/// The other row of the pair.
fn partner(kind: TriggerTargetKind) -> TriggerTargetKind {
    match kind {
        TriggerTargetKind::UnhidePopulation => TriggerTargetKind::UnlockPopulation,
        TriggerTargetKind::UnlockPopulation => TriggerTargetKind::UnhidePopulation,
        TriggerTargetKind::UnhideObject => TriggerTargetKind::UnlockObject,
        TriggerTargetKind::UnlockObject => TriggerTargetKind::UnhideObject,
    }
}

/// Show `state` in the panel.
pub(crate) fn show(form: &NativeForm, resources: &Resources, state: &TriggerState) {
    show_mode(form, state.mode);
    let mut state = state.clone();
    for kind in KINDS {
        let vars = trigger_target_vars(kind);
        let target = target_mut(&mut state, kind);
        form.set_text(vars.button, &target.label);
        form.set_text(vars.amount, &target.amount);
        form.set_text(vars.guid, &target.guid);
    }
    let image = if state.bind {
        "bt_trigger_bind.bmp"
    } else {
        "bt_trigger_bind_d.bmp"
    };
    form.set_image("$BTTRIGGERBIND", resources, image);
}

/// `HANDLETRIGGERRADIO` (57322): check the radio button and show the rows
/// that belong to it.
pub(crate) fn show_mode(form: &NativeForm, mode: TriggerMode) {
    for (var, radio) in RADIOS {
        form.set_checked(var, radio == mode);
    }
    let enabled = mode != TriggerMode::Always;
    let all = mode == TriggerMode::Unset;
    for var in ["$LBLTRIG1", "$LBLTRIG2"] {
        form.set_enabled_var(var, enabled);
    }
    for kind in KINDS {
        let vars = trigger_target_vars(kind);
        let population = matches!(
            kind,
            TriggerTargetKind::UnhidePopulation | TriggerTargetKind::UnlockPopulation
        );
        if !enabled {
            form.set_enabled_var(vars.button, false);
            form.set_enabled_var(vars.amount, false);
            continue;
        }
        let used = all || population == (mode == TriggerMode::Population);
        if used {
            form.set_enabled_var(vars.button, true);
            form.set_enabled_var(vars.amount, true);
        }
        form.set_visible_var(vars.button, used);
        // "Object is unlocked" has no amount.
        form.set_visible_var(vars.amount, used && mode != TriggerMode::Unlock);
    }
}

/// The state the controls show, after a quick file or a right click changed
/// them.
pub(crate) fn read(form: &NativeForm) -> TriggerState {
    let mut state = TriggerState {
        mode: RADIOS
            .into_iter()
            .find(|(var, _)| form.is_checked(var))
            .map(|(_, mode)| mode)
            .unwrap_or(TriggerMode::Unset),
        bind: bound(),
        ..TriggerState::default()
    };
    for kind in KINDS {
        let vars = trigger_target_vars(kind);
        *target_mut(&mut state, kind) = TriggerTarget {
            label: form.text(vars.button),
            amount: form.text(vars.amount),
            guid: form.text(vars.guid),
        };
    }
    state
}

/// The state before `FINDTRIGGERS` looks for the triggers of a new object.
/// Farm and Public open without a checked radio button, and only triggers
/// about the population check one (63494).
pub(crate) fn before_search(form: &NativeForm) -> TriggerState {
    let unset = !RADIOS.into_iter().any(|(var, _)| form.is_checked(var));
    TriggerState {
        mode: if unset {
            TriggerMode::Unset
        } else {
            TriggerMode::Always
        },
        bind: bound(),
        ..TriggerState::default()
    }
}

/// What the panel needs from its editor.
pub(crate) struct TriggerPanel<'a> {
    pub form: &'a NativeForm,
    pub lang: Lang,
    pub resources: &'a Resources,
    pub loaded: Option<&'a LoadedCatalog>,
    pub texts: &'a GameTexts,
    pub seam: &'a mut PickerSeam,
    /// Object whose triggers `$BTFINDTRIGGER` searches.
    pub guid: &'a str,
    /// The Item editor searches other asset pools.
    pub scope: AssetPoolScope,
}

impl TriggerPanel<'_> {
    /// Handle a `WM_COMMAND` of the editor's window. Returns the new state
    /// when `var` belongs to the panel; the editor only has to store it.
    pub(crate) fn command(
        &mut self,
        var: &str,
        code: u16,
        state: &TriggerState,
    ) -> Option<TriggerState> {
        const EN_CHANGE: u16 = 0x0300;
        const BN_CLICKED: u16 = 0;
        let mut state = state.clone();
        if let Some(kind) = KINDS
            .into_iter()
            .find(|kind| trigger_target_vars(*kind).amount == var)
        {
            if code == EN_CHANGE {
                self.amount_changed(kind, &mut state);
            }
            return Some(state);
        }
        if let Some((_, mode)) = RADIOS.into_iter().find(|(radio, _)| *radio == var) {
            if code == BN_CLICKED && self.form.is_checked(var) {
                state.mode = mode;
                show_mode(self.form, mode);
            }
            return Some(state);
        }
        let kind = trigger_target_kind_for_var(var);
        if kind.is_none()
            && !matches!(
                var,
                "$BTTRIGGERBIND" | "$BTFINDTRIGGER" | "$BTIMPORTTRIGGER"
            )
        {
            return None;
        }
        if code != BN_CLICKED {
            return Some(state);
        }
        match (var, kind) {
            (_, Some(kind)) => {
                let population = matches!(
                    kind,
                    TriggerTargetKind::UnhidePopulation | TriggerTargetKind::UnlockPopulation
                );
                let request = if population {
                    QuickRequest::new(TRIGGER_POPULATION_FILTER, 0)
                } else {
                    QuickRequest::new(TRIGGER_OBJECT_FILTER, 1)
                };
                if let Some(guid) = self.quick_load(&request) {
                    state = apply_trigger_target_pick(&state, kind, &guid, self.texts);
                }
            }
            ("$BTTRIGGERBIND", _) => {
                state.bind = !state.bind;
                BOUND.with(|bound| bound.set(state.bind));
            }
            ("$BTFINDTRIGGER", _) => {
                let guid = self.guid.to_owned();
                state = self.find(&guid, true, state);
            }
            _ => {
                // 52256
                let request = QuickRequest::new(
                    "_tFarmsAll;_tFactoriesAll;_iItemsAll;_pProductsAll;_sShipsAll",
                    2,
                );
                if let Some(guid) = self.quick_load(&request) {
                    state = self.find(&guid, false, state);
                }
            }
        }
        show(self.form, self.resources, &state);
        Some(state)
    }

    /// A typed amount; the linked row gets the same one (45400).
    fn amount_changed(&self, kind: TriggerTargetKind, state: &mut TriggerState) {
        let vars = trigger_target_vars(kind);
        let text = self.form.text(vars.amount);
        let bind = state.bind;
        let target = target_mut(state, kind);
        if target.amount == text {
            return;
        }
        target.amount.clone_from(&text);
        if bind {
            let other = partner(kind);
            target_mut(state, other).amount.clone_from(&text);
            self.form.set_text(trigger_target_vars(other).amount, &text);
        }
    }

    fn quick_load(&mut self, request: &QuickRequest<'_>) -> Option<String> {
        pick_quick(
            self.seam,
            self.form.hwnd,
            self.lang,
            self.resources,
            self.loaded,
            self.texts,
            request,
        )
        .into_iter()
        .next()
    }

    fn find(&self, guid: &str, force: bool, state: TriggerState) -> TriggerState {
        crate::data::save_tools::find_triggers(
            self.form.hwnd,
            self.lang,
            self.resources,
            self.texts,
            guid,
            &state,
            self.scope,
            force,
        )
        .unwrap_or(state)
    }
}

/// Trigger target row of one of the four AutoIt button variables
/// (`$BTTRIGGERUNHIDEPOPULATION` … `$BTTRIGGERUNLOCKOBJECT`).
pub(crate) fn trigger_target_kind_for_var(var: &str) -> Option<TriggerTargetKind> {
    match var {
        "$BTTRIGGERUNHIDEPOPULATION" => Some(TriggerTargetKind::UnhidePopulation),
        "$BTTRIGGERUNLOCKPOPULATION" => Some(TriggerTargetKind::UnlockPopulation),
        "$BTTRIGGERUNHIDEOBJECT" => Some(TriggerTargetKind::UnhideObject),
        "$BTTRIGGERUNLOCKOBJECT" => Some(TriggerTargetKind::UnlockObject),
        _ => None,
    }
}

/// Apply a picked trigger target GUID to the editors' string-based trigger
/// panel state (`CHECKTRIGGERRADIO` 52262–52321): the chosen row gets the
/// GUID with amount `"1"`; object rows copy to the paired row when its GUID
/// was empty, and `$G_BIND_TRIGGERS` copies to the paired row for both
/// object and population pairs. Labels come from `TEXTFORID`.
pub(crate) fn apply_trigger_target_pick(
    state: &TriggerState,
    kind: TriggerTargetKind,
    guid: &str,
    texts: &GameTexts,
) -> TriggerState {
    let guid = guid.trim();
    if guid.is_empty() {
        return state.clone();
    }
    let label = texts.text_for_id(guid);
    let target = |label: String| TriggerTarget {
        label,
        amount: "1".to_owned(),
        guid: guid.to_owned(),
    };
    let bind = state.bind;
    let mut next = state.clone();
    match kind {
        TriggerTargetKind::UnhidePopulation => {
            next.unhide_population = target(label.clone());
            if bind {
                next.unlock_population = target(label);
            }
        }
        TriggerTargetKind::UnlockPopulation => {
            next.unlock_population = target(label.clone());
            if bind {
                next.unhide_population = target(label);
            }
        }
        TriggerTargetKind::UnhideObject => {
            let other_empty = state.unlock_object.guid.trim().is_empty();
            next.unhide_object = target(label.clone());
            if other_empty || bind {
                next.unlock_object = target(label);
            }
        }
        TriggerTargetKind::UnlockObject => {
            let other_empty = state.unhide_object.guid.trim().is_empty();
            next.unlock_object = target(label.clone());
            if other_empty || bind {
                next.unhide_object = target(label);
            }
        }
    }
    next.bind = bind;
    next
}
