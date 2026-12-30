//! The trigger panel of the editors (`CREATETRIGGERGUI` 66624): showing and
//! reading its controls and what they do when used (`HANDLETRIGGERRADIO`
//! 57322, `CHECKTRIGGERRADIO` 52188).

use std::cell::Cell;

use crate::app::{PickerSeam, apply_trigger_target_pick, pick_quick, trigger_target_kind_for_var};
use crate::form::Lang;
use crate::loader::LoadedCatalog;
use crate::native::NativeForm;
use crate::product::{TriggerMode, TriggerState, TriggerTarget};
use crate::quickload::QuickRequest;
use crate::resources::Resources;
use crate::texts::GameTexts;
use crate::trigger_output::{AssetPoolScope, TriggerTargetKind, trigger_target_vars};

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
        let used = population == (mode == TriggerMode::Population);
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
            .unwrap_or_default(),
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
        crate::save_tools::find_triggers(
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
