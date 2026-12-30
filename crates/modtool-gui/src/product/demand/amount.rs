//! Consumption rates (`1 / Amount`), their buttons and colours.

use super::*;

/// Tourists population GUID (`$ID = 601379`, 50112 / 50255) with the ×20
/// consumption-rate display factor.
pub const TOURIST_POPULATION_GUID: &str = "601379";

/// `GUICtrlRead($PRODPOPVALUES[$Q]) / 20` (50113) / `Round(1 / $VAL) * 20`
/// (50256).
pub const TOURIST_AMOUNT_FACTOR: f64 = 20.0;

/// Rate button → amount delta (71564–71597): DOWN2 +10, DOWN1 +1, UP1 −1,
/// UP2 −10 (`$FLOAT` is the displayed consumption rate; higher = lower
/// consumption).
pub const RATE_BUTTON_DELTAS: [(&str, i64); 4] = [
    (PRODPOP_RATE_DOWN2_VAR, 10),
    (PRODPOP_RATE_DOWN1_VAR, 1),
    (PRODPOP_RATE_UP1_VAR, -1),
    (PRODPOP_RATE_UP2_VAR, -10),
];

/// Rate button + image names (63005–63016, 63099–63102, 71564–71597).
pub const PRODPOP_RATE_DOWN1_VAR: &str = "$PRODPOP_BTRATEDOWN1";

pub const PRODPOP_RATE_DOWN2_VAR: &str = "$PRODPOP_BTRATEDOWN2";

pub const PRODPOP_RATE_UP1_VAR: &str = "$PRODPOP_BTRATEUP1";

pub const PRODPOP_RATE_UP2_VAR: &str = "$PRODPOP_BTRATEUP2";

/// `$COL_BACKCOLOR` (38611).
pub const COL_BACKCOLOR: i32 = 14_340_007;

/// `$COL_YELLOW` (38609) — `SUM > MAX` rows.
pub const COL_YELLOW: i32 = 15_843_084;

/// `$COL_RED` (38603) — `SUM < MAX` rows.
pub const COL_RED: i32 = 15_769_760;

/// `$COL_GREEN` (38605) — amount colour for `Int(amount) >= 8000`.
pub const COL_GREEN: i32 = 10_547_360;

/// `$COL_SHADE` (38610) — `$PRODPOP_LRESIDENTSLIST` background (63075).
pub const COL_SHADE: i32 = 14_735_028;

/// AutoIt numeric-prefix conversion (`"3600abc"` → `3600`, `".5"` → `0.5`,
/// `""` → `None`).
pub(super) fn parse_autoit_number(text: &str) -> Option<f64> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    let bytes = trimmed.as_bytes();
    let mut index = 0usize;
    if matches!(bytes[0], b'+' | b'-') {
        index = 1;
    }
    let mut digits = false;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits = true;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits = true;
        }
    }
    if !digits {
        return None;
    }
    if index < bytes.len() && matches!(bytes[index], b'e' | b'E') {
        let mut probe = index + 1;
        if probe < bytes.len() && matches!(bytes[probe], b'+' | b'-') {
            probe += 1;
        }
        let start = probe;
        while probe < bytes.len() && bytes[probe].is_ascii_digit() {
            probe += 1;
        }
        if probe > start {
            index = probe;
        }
    }
    trimmed[..index].parse::<f64>().ok()
}

pub(super) fn format_autoit_number(value: f64) -> String {
    if !value.is_finite() {
        return "0".to_owned();
    }
    if value.fract() == 0.0 && value.abs() < 9.0e15 {
        format!("{}", value as i64)
    } else {
        let mut text = format!("{value:.10}");
        while text.ends_with('0') {
            text.pop();
        }
        if text.ends_with('.') {
            text.pop();
        }
        text
    }
}

/// `REFRESHDEMANDVALUES` / `REFRESHDEMAND` display conversion of an
/// `<Amount>` value: `Round(1 / Amount)` — and for Tourists (`601379`)
/// `Round(1 / Amount) * 20` in `REFRESHDEMANDVALUES` (50254–50259).
///
/// Pass `population_guid = ""` for the `REFRESHDEMAND` quirk (50347–50349),
/// which never applies the ×20 factor. Returns `None` for empty, zero,
/// non-numeric or non-finite amounts (fixed defect: original divide-by-zero).
pub fn amount_display_value(amount: &str, population_guid: &str) -> Option<String> {
    let value = parse_autoit_number(amount)?;
    if !value.is_finite() || value == 0.0 {
        return None;
    }
    let base = autoit_round(1.0 / value);
    let result = if population_guid.trim() == TOURIST_POPULATION_GUID {
        base.saturating_mul(TOURIST_AMOUNT_FACTOR as i64)
    } else {
        base
    };
    Some(result.to_string())
}

/// `SAVEDEMANDVALUES` conversion of the consumption-rate input to
/// `<Amount>`: `StringFormat("%1.8f", 1 / value)` — and for Tourists
/// `StringFormat("%1.8f", 1 / (value / 20))` (50111–50116). Returns `None`
/// for empty, zero, non-numeric or non-finite input (fixed defect: the
/// caller removes `<Amount>` instead of dividing by zero).
pub fn amount_save_value(value: &str, population_guid: &str) -> Option<String> {
    let rate = parse_autoit_number(value)?;
    if !rate.is_finite() || rate == 0.0 {
        return None;
    }
    let divisor = if population_guid.trim() == TOURIST_POPULATION_GUID {
        rate / TOURIST_AMOUNT_FACTOR
    } else {
        rate
    };
    if divisor == 0.0 || !divisor.is_finite() {
        return None;
    }
    Some(format!("{:.8}", 1.0 / divisor))
}

pub(super) fn balance_of(sum: i64, max: i64) -> SupplyBalance {
    if sum > max {
        SupplyBalance::Over
    } else if sum < max {
        SupplyBalance::Under
    } else {
        SupplyBalance::Equal
    }
}

pub(super) fn row_colour_for_refresh(balance: SupplyBalance) -> Option<i32> {
    // REFRESHDEMAND 50357–50361: yellow when SUM > MAX, red when SUM < MAX;
    // equal rows keep the list background.
    match balance {
        SupplyBalance::Over => Some(COL_YELLOW),
        SupplyBalance::Under => Some(COL_RED),
        SupplyBalance::Equal => None,
    }
}

pub(super) fn row_colour_after_save(balance: SupplyBalance) -> i32 {
    // SAVEDEMANDVALUES 50136–50145.
    match balance {
        SupplyBalance::Over => COL_YELLOW,
        SupplyBalance::Under => COL_RED,
        SupplyBalance::Equal => COL_BACKCOLOR,
    }
}

/// Amount delta of a rate-button variable (`71564–71597`). Shift does not
/// change rate-button steps in the source (it only scales the mouse wheel).
pub fn rate_button_delta(var: &str, _shift: bool) -> Option<i64> {
    RATE_BUTTON_DELTAS
        .iter()
        .find(|(name, _)| *name == var)
        .map(|(_, delta)| *delta)
}

/// Amount delta of a mouse-wheel step (`71543–71562`): wheel up (`1`)
/// decreases by `DELTA`, wheel down (`-1`) increases by `DELTA`; `DELTA = 10`
/// or `100` while Shift is held.
pub fn wheel_delta(wheel: i32, shift: bool) -> Option<i64> {
    let delta = if shift { 100 } else { 10 };
    match wheel {
        1 => Some(-delta),
        -1 => Some(delta),
        _ => None,
    }
}

/// `Int(GUICtrlRead($PRODPOPVALUES[$POPVAL_AMOUNT]))` thresholds
/// (71629–71636).
pub fn amount_colour_rgb(amount_text: &str) -> i32 {
    let value = autoit_int(amount_text);
    if value < 1000 {
        COL_RED
    } else if value < 2000 {
        COL_YELLOW
    } else if value < 8000 {
        COL_BACKCOLOR
    } else {
        COL_GREEN
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn amount_conversion_matches_source_formatting_and_tourist_factor() {
        // Farmer 1010200: 0.0004166667 ↔ 2400.
        assert_eq!(
            amount_display_value("0.0004166667", "15000000").as_deref(),
            Some("2400")
        );
        assert_eq!(
            amount_save_value("2400", "15000000").as_deref(),
            Some("0.00041667")
        );
        assert_eq!(
            amount_save_value("3600", "15000000").as_deref(),
            Some("0.00027778")
        );
        // Tourists (601379): 0.008333333 → 2400 via Round(1/x)*20.
        assert_eq!(
            amount_display_value("0.008333333", TOURIST_POPULATION_GUID).as_deref(),
            Some("2400")
        );
        assert_eq!(
            amount_save_value("2400", TOURIST_POPULATION_GUID).as_deref(),
            Some("0.00833333")
        );
        // The REFRESHDEMAND side effect passes "" and never applies ×20.
        assert_eq!(
            amount_display_value("0.008333333", "").as_deref(),
            Some("120")
        );
        // Zero / empty / garbage never divide by zero.
        assert_eq!(amount_display_value("0", "15000000"), None);
        assert_eq!(amount_display_value("", "15000000"), None);
        assert_eq!(amount_display_value("abc", "15000000"), None);
        assert_eq!(amount_save_value("0", "15000000"), None);
        assert_eq!(amount_save_value("", "15000000"), None);
        assert_eq!(amount_save_value("oops", "15000000"), None);
    }

    #[test]
    fn rounding_and_number_helpers_follow_autoit() {
        assert_eq!(autoit_round(0.5), 1);
        assert_eq!(autoit_round(1.5), 2);
        assert_eq!(autoit_round(2.5), 3);
        assert_eq!(autoit_round(-0.5), -1);
        assert_eq!(autoit_round(6666.666), 6667);
        assert_eq!(parse_autoit_number(" 12.5abc"), Some(12.5));
        assert_eq!(parse_autoit_number("-.5"), Some(-0.5));
        assert_eq!(parse_autoit_number(""), None);
        assert_eq!(autoit_int("3600.9"), 3600);
        assert_eq!(autoit_int(""), 0);
    }

    #[test]
    fn rate_button_wheel_and_colour_thresholds_match_product_editor() {
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEDOWN2", false), Some(10));
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEDOWN1", false), Some(1));
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEUP1", false), Some(-1));
        assert_eq!(rate_button_delta("$PRODPOP_BTRATEUP2", false), Some(-10));
        assert_eq!(rate_button_delta("$PRODPOP_BTDELCONSUMER", false), None);
        assert_eq!(wheel_delta(1, false), Some(-10));
        assert_eq!(wheel_delta(-1, false), Some(10));
        assert_eq!(wheel_delta(1, true), Some(-100));
        assert_eq!(wheel_delta(-1, true), Some(100));
        assert_eq!(wheel_delta(0, false), None);
        assert_eq!(amount_colour_rgb(""), COL_RED);
        assert_eq!(amount_colour_rgb("999"), COL_RED);
        assert_eq!(amount_colour_rgb("1000"), COL_YELLOW);
        assert_eq!(amount_colour_rgb("1999"), COL_YELLOW);
        assert_eq!(amount_colour_rgb("2000"), COL_BACKCOLOR);
        assert_eq!(amount_colour_rgb("7999"), COL_BACKCOLOR);
        assert_eq!(amount_colour_rgb("8000"), COL_GREEN);
    }
}
