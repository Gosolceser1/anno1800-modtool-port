//! The users and their first GUIDs.

use super::*;

impl Settings {
    /// Reconcile the current user's `<users>` mapping with `base_guid`.
    ///
    /// If a mapping exists case-insensitively, its position and case are
    /// kept, its GUID becomes `base_guid`, and `user_name` adopts that
    /// spelling so `user_name`/`<users>` round-trip identically. If no
    /// mapping exists, one is appended.
    pub fn normalize_users(&mut self) {
        let canonical = normalize_user_list(&mut self.users, &self.user_name, self.base_guid);
        self.user_name = canonical;
    }

    /// The `<users>` mapping that [`Settings::render_ini`] will write: a
    /// clone with the current user reconciled, without mutating `self`.
    pub fn effective_users(&self) -> Vec<UserBaseGuid> {
        let mut users = self.users.clone();
        normalize_user_list(&mut users, &self.user_name, self.base_guid);
        users
    }

    /// `render_ini` and `normalize_users` share this view.
    pub(super) fn effective_user_state(&self) -> (Vec<UserBaseGuid>, String) {
        let mut users = self.users.clone();
        let canonical = normalize_user_list(&mut users, &self.user_name, self.base_guid);
        (users, canonical)
    }

    /// Select a user in the About dialog combo (`$IUSER` event,
    /// 65645–65652).
    ///
    /// * Known user (case-insensitive): becomes the current user and its
    ///   stored base GUID replaces `base_guid`.
    /// * Unknown user: is added with the current `base_guid`; the current
    ///   base GUID is kept.
    /// * Empty name: no change (`selected = false`).
    pub fn select_user(&mut self, name: &str) -> UserSelection {
        let trimmed = name.trim();
        if trimmed.is_empty() {
            return UserSelection {
                selected: false,
                added: false,
                user_name: self.user_name.clone(),
                base_guid: self.base_guid,
            };
        }
        if let Some(entry) = self
            .users
            .iter()
            .find(|user| user.name.eq_ignore_ascii_case(trimmed))
            .cloned()
        {
            self.user_name = entry.name.clone();
            self.base_guid = entry.base_guid;
            return UserSelection {
                selected: true,
                added: false,
                user_name: entry.name,
                base_guid: entry.base_guid,
            };
        }
        self.users
            .push(UserBaseGuid::new(trimmed.to_owned(), self.base_guid));
        self.user_name = trimmed.to_owned();
        UserSelection {
            selected: true,
            added: true,
            user_name: self.user_name.clone(),
            base_guid: self.base_guid,
        }
    }

    /// Set `base_guid` within the supported range and reconcile the current
    /// user's mapping.
    pub fn set_base_guid(&mut self, base_guid: u32) -> Result<(), SettingsError> {
        if !(BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&base_guid) {
            return Err(SettingsError::BaseGuidOutOfRange(base_guid));
        }
        self.base_guid = base_guid;
        self.normalize_users();
        Ok(())
    }

    /// `$BTSETTINGSCLOSE` (65734–65737): commit the user field and the base
    /// GUID field, adding the user if it is new and updating the mapping of
    /// an existing user (the original only added when absent, leaving stale
    /// mappings).
    pub fn update_current_user(
        &mut self,
        user_name: &str,
        base_guid: u32,
    ) -> Result<(), SettingsError> {
        if !(BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&base_guid) {
            return Err(SettingsError::BaseGuidOutOfRange(base_guid));
        }
        let trimmed = user_name.trim();
        self.user_name = if trimmed.is_empty() {
            DEFAULT_USER_NAME.to_owned()
        } else {
            trimmed.to_owned()
        };
        self.base_guid = base_guid;
        self.normalize_users();
        Ok(())
    }

    /// `$BTBASEGUIDINC`/`$BTBASEGUIDDEC` (65653–65660): move by `steps`
    /// thousand-GUID steps; the last thousand is left free for new objects.
    pub fn adjust_base_guid(&mut self, steps: i32) -> u32 {
        let current = if (BASE_GUID_LOWEST..=BASE_GUID_HIGHEST).contains(&self.base_guid) {
            i64::from(self.base_guid)
        } else {
            i64::from(DEFAULT_BASE_GUID)
        };
        let target = (current + i64::from(steps) * 1000).clamp(
            i64::from(BASE_GUID_LOWEST),
            i64::from(BASE_GUID_HIGHEST) - 1000,
        );
        self.base_guid = target as u32;
        self.normalize_users();
        self.base_guid
    }

    /// Apply the About dialog's base GUID input (`LANGVALID($BTNEWBASEGUID)`,
    /// 55037–55053). Sets the validated value and reconciles users only when
    /// the input is valid; invalid input leaves settings untouched so the
    /// disabled Close button cannot commit it.
    pub fn try_set_base_guid_input(&mut self, input: &str) -> BaseGuidValidation {
        let validation = validate_base_guid_input(input);
        if let Some(value) = validation.value {
            self.base_guid = value;
            self.normalize_users();
        }
        validation
    }
}

/// Result of [`Settings::select_user`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserSelection {
    /// Whether a user is selected (false for an empty name).
    pub selected: bool,
    /// Whether a new mapping was added.
    pub added: bool,
    /// Current user name after the selection.
    pub user_name: String,
    /// Current base GUID after the selection.
    pub base_guid: u32,
}

/// Find or add the mapping for `user_name`, set its GUID to `base_guid`, and
/// return the canonical spelling to store in `user_name`.
fn normalize_user_list(users: &mut Vec<UserBaseGuid>, user_name: &str, base_guid: u32) -> String {
    let wanted = if user_name.trim().is_empty() {
        DEFAULT_USER_NAME
    } else {
        user_name
    };
    if let Some(entry) = users
        .iter_mut()
        .find(|user| user.name.eq_ignore_ascii_case(wanted))
    {
        entry.base_guid = base_guid;
        entry.name.clone()
    } else {
        users.push(UserBaseGuid::new(wanted, base_guid));
        wanted.to_owned()
    }
}

pub(super) fn upsert_user(users: &mut Vec<UserBaseGuid>, name: &str, base_guid: u32) {
    if let Some(entry) = users
        .iter_mut()
        .find(|user| user.name.eq_ignore_ascii_case(name))
    {
        entry.base_guid = base_guid;
    } else {
        users.push(UserBaseGuid::new(name, base_guid));
    }
}
