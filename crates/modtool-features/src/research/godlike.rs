//! The list of the best items (REFRESHGODLIKES).

use super::*;

/// Kind of a Godlike list row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GodlikeListKind {
    /// One of the five quality header rows.
    QualityHeader(Quality),
    /// A Godlike item row; the index is its position in [`GODLIKE_GUIDS`].
    Item(usize),
}

/// One row of `$LGODLIKELIST` as produced by `REFRESHGODLIKES`.
///
/// `background` is the raw AutoIt `GUICtrlSetBkColor` value from
/// [`GODLIKE_COLORS`]; `group` is the colour index `0..=3`. Header rows use
/// colour 0. Item rows use the legacy cycling group: the first four GUIDs
/// have group 1, the next four group 2, then 3, then 0, and so on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodlikeListRow {
    /// Header or item.
    pub kind: GodlikeListKind,
    /// Display name (header label or `TEXTFORID(GUID)`).
    pub name: String,
    /// Second list column (header index `"0"`–`"4"`, or the item GUID).
    pub guid: String,
    /// Raw background colour.
    pub background: u32,
    /// Colour-group index `0..=3`.
    pub group: usize,
}

impl GodlikeListRow {
    /// `true` when this is a clickable Godlike item row (not a header).
    pub fn is_item(&self) -> bool {
        matches!(self.kind, GodlikeListKind::Item(_))
    }

    /// The target this row selects.
    pub fn target(&self) -> GodlikeTarget {
        GodlikeTarget::from_list_guid(&self.guid)
    }
}

/// `REFRESHGODLIKES` (source 69950–69988): build the quality header rows and
/// the Godlike item rows.
///
/// The legacy function first adds five rows `Common`–`Legendary` with
/// `GODLIKE_COLORS[0]`, then iterates [`GODLIKE_GUIDS`] in order. The loop
/// stops at the first GUID whose `TEXTFORID` text is empty. `2000006004` is
/// shown only while the bonus mod is enabled (otherwise it is treated as
/// hidden `"x"` without stopping the loop). The returned rows retain the
/// legacy group/colour assignment so the GUI can reproduce the list colours;
/// the English quality labels are returned untranslated.
pub fn refresh_godlikes(names: &NameTable, bonus_mods: bool) -> Vec<GodlikeListRow> {
    let mut rows = Vec::new();
    for quality in Quality::ALL {
        rows.push(GodlikeListRow {
            kind: GodlikeListKind::QualityHeader(quality),
            name: quality.as_str().to_owned(),
            guid: quality.index().to_string(),
            background: GODLIKE_COLORS[0],
            group: 0,
        });
    }
    let mut color_group = 0usize;
    for (index, guid) in GODLIKE_GUIDS.iter().enumerate() {
        if index % 4 == 0 {
            color_group += 1;
            if color_group > 3 {
                color_group = 0;
            }
        }
        let value = if *guid == BONUS_ONLY_GODLIKE && !bonus_mods {
            "x".to_owned()
        } else {
            names.text_for_id(guid)
        };
        if value.is_empty() {
            break;
        }
        if value != "x" {
            rows.push(GodlikeListRow {
                kind: GodlikeListKind::Item(index),
                name: names.text_for_id(guid),
                guid: (*guid).to_owned(),
                background: GODLIKE_COLORS[color_group],
                group: color_group,
            });
        }
    }
    rows
}

/// `UPDATEONERESEARCH` (source 70469–70508) as data: the label, form fields,
/// icon/backdrop choices and balancing GUID for a selected row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GodlikeSelection {
    /// Selected target.
    pub target: GodlikeTarget,
    /// Text for `$SELGODLIKE` (`TEXTFORID` or the quality label).
    pub label: String,
    /// Values to put into the five edit fields.
    pub form: GodlikeForm,
    /// Hidden balancing UUID field (`$IGUID_TR`).
    pub balancing_guid: String,
    /// Backdrop bitmap name (`back_<quality>.bmp` / `back_common.bmp`).
    pub backdrop: String,
    /// Quality header, if this is a quality row.
    pub quality: Option<Quality>,
}

/// `UPDATEONERESEARCH` (source 70469–70508): resolve a selected list target
/// into form values.
///
/// Unlike the original, an unknown item GUID returns
/// [`ResearchError::UnknownTarget`] instead of leaving the previous form on
/// screen. `names` provides `TEXTFORID`; `icons` provides `ICONFORID`.
pub fn update_one_research(
    data: &ResearchData,
    target: &GodlikeTarget,
    names: &NameTable,
) -> Result<GodlikeSelection, ResearchError> {
    let cost = data
        .target_cost(target)
        .ok_or_else(|| ResearchError::UnknownTarget(target.key()))?;
    let (label, backdrop, quality) = match target {
        GodlikeTarget::Quality(quality) => (
            quality.as_str().to_owned(),
            quality.backdrop_file(),
            Some(*quality),
        ),
        GodlikeTarget::Item(guid) => (names.text_for_id(guid), "back_common.bmp".to_owned(), None),
    };
    Ok(GodlikeSelection {
        target: target.clone(),
        label,
        form: cost.form(),
        balancing_guid: cost.balancing_guid.clone(),
        backdrop,
        quality,
    })
}

/// Result of `SAVEONERESEARCH`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SavedGodlike {
    /// Target whose in-memory row was updated.
    pub target: GodlikeTarget,
    /// Effective form values after the update (times may have been normalised
    /// to `m:ss`).
    pub form: GodlikeForm,
    /// `true` when at least one time field was normalised (`$UPDATE = 1` and
    /// the input had no colon).
    pub normalized_times: bool,
}

/// `SAVEONERESEARCH` (source 70432–70468): copy the ticked form fields into
/// one target row.
///
/// `update` mirrors `$UPDATE`: when `true`, time values without `:` are
/// normalised with `Int(value) & ":00"` and returned in
/// [`SavedGodlike::form`] so the GUI can update its inputs. Unknown targets
/// return [`ResearchError::UnknownTarget`]; the legacy loop silently did
/// nothing when a GUID was not in `$GODLIKEGUIDS`.
pub fn save_one_research(
    data: &mut ResearchData,
    target: &GodlikeTarget,
    form: &GodlikeForm,
    checks: GodlikeChecks,
    update: bool,
) -> Result<SavedGodlike, ResearchError> {
    let mut effective = form.clone();
    let mut normalized_times = false;
    if update {
        if !effective.min_time.contains(':') {
            effective.min_time = normalize_time_input(&effective.min_time);
            normalized_times = true;
        }
        if !effective.max_time.contains(':') {
            effective.max_time = normalize_time_input(&effective.max_time);
            normalized_times = true;
        }
    }
    let cost = data.require_target_mut(target)?;
    if checks.min_workforce {
        cost.min_workforce = effective.min_workforce.clone();
    }
    if checks.min_time {
        cost.min_time.apply_text(&effective.min_time);
    }
    if checks.max_workforce {
        cost.max_workforce = effective.max_workforce.clone();
    }
    if checks.max_time {
        cost.max_time.apply_text(&effective.max_time);
    }
    if checks.max_points_cost {
        let previous_positive = autoit_int(&cost.max_points_cost) > 0;
        let new_text = effective.max_points_cost.trim().to_owned();
        let new_positive = autoit_int(&new_text) > 0;
        if !new_positive && (previous_positive || !new_text.is_empty()) {
            cost.max_points_cost_cleared = true;
        } else if new_positive {
            cost.max_points_cost_cleared = false;
        }
        cost.max_points_cost = effective.max_points_cost.clone();
    }
    Ok(SavedGodlike {
        target: target.clone(),
        form: effective,
        normalized_times,
    })
}
