//! Settings (PLAN.md §6): loading, applying and saving them, the hotkeys, and
//! the switches (Disable, Incognito, one-time stop).

use super::*;

impl App {
    /// One-time stop on, or off again.
    pub(super) fn toggle_once(&mut self, hwnd: HWND) {
        let text = if self.once != 0 {
            self.once = 0;
            strings::TOAST_ONCE_OFF
        } else {
            self.once_tokens = self.once_tokens.wrapping_add(1).max(1);
            self.once = self.once_tokens;
            strings::TOAST_ONCE_ON
        };
        dlog!("one-time stop {}", if self.once != 0 { "on" } else { "off" });
        self.update_tip();
        self.show_toast(hwnd, text, TOAST_MS * 3);
    }

    /// Incognito on or off (tray menu).
    pub(super) fn toggle_incognito(&mut self, hwnd: HWND) {
        self.incognito = !self.incognito;
        dlog!("incognito {}", if self.incognito { "on" } else { "off" });
        self.update_tip();
        let text = if self.incognito { strings::TOAST_INCOGNITO_ON } else { strings::TOAST_INCOGNITO_OFF };
        self.show_toast(hwnd, text, ERROR_TOAST_MS);
    }

    /// Registers the `[hotkeys]` settings, replacing what was registered.
    /// Returns a note naming the first key that another program has.
    pub(super) fn register_hotkeys(&mut self, hwnd: HWND) -> Option<String> {
        let s = &self.settings;
        let keys: [(i32, Option<Hotkey>, &str); 11] = [
            (HK_ACTION_MODE, s.action_mode_key, strings::HOTKEY_ACTION_MODE),
            (HK_PITSWAP, s.pitswap_key, strings::HOTKEY_PITSWAP),
            (HK_ONE_TIME_STOP, s.one_time_stop_key, strings::HOTKEY_ONE_TIME_STOP),
            (HK_HISTORY, s.history_key, strings::HOTKEY_HISTORY),
            (HK_ORGANIZER, s.organizer_key, strings::HOTKEY_ORGANIZER),
            (HK_HOLD_CLIP, s.hold_clip_key, strings::HOTKEY_HOLD_CLIP),
            (HK_COPY_FILE_PATH, s.copy_file_path_key, strings::HOTKEY_COPY_FILE_PATH),
            (HK_COPY_FOLDER_PATH, s.copy_folder_path_key, strings::HOTKEY_COPY_FOLDER_PATH),
            (HK_COPY_FILE_DATA, s.copy_file_data_key, strings::HOTKEY_COPY_FILE_DATA),
            (HK_DISABLE, s.disable_key, strings::HOTKEY_DISABLE),
            (HK_INCOGNITO, s.incognito_key, strings::HOTKEY_INCOGNITO),
        ];
        let mut failed = Vec::new();
        for (id, key, what) in keys {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
            let Some(h) = key else { continue };
            let mods = HOT_KEY_MODIFIERS(h.mods) | MOD_NOREPEAT;
            match unsafe { RegisterHotKey(Some(hwnd), id, mods, h.vk) } {
                Ok(()) => dlog!("hotkey {h} for {what}"),
                Err(e) => {
                    dlog!("hotkey {h} for {what}: {e}");
                    failed.push(strings::hotkey_failed_toast(&h.to_string(), what));
                }
            }
        }
        failed.extend(self.register_quick_paste(hwnd));
        failed.into_iter().next()
    }

    /// Registers quick paste's 18 keys (the modifiers with 1 to 9 and numpad
    /// 1 to 9), or only removes them while disabled, so that the keys reach
    /// programs then. Returns a note naming a key another program has.
    pub(super) fn register_quick_paste(&mut self, hwnd: HWND) -> Option<String> {
        for id in HK_QUICK_ALL {
            unsafe {
                let _ = UnregisterHotKey(Some(hwnd), id);
            }
        }
        let m = self.settings.quick_paste.filter(|_| self.enabled)?;
        let mut failed = None;
        for n in 1..=9u32 {
            for (id, vk) in [(HK_QUICK + n as i32, 0x30 + n), (HK_QUICK_NUMPAD + n as i32, VK_NUMPAD0 + n)] {
                let mods = HOT_KEY_MODIFIERS(m.0) | MOD_NOREPEAT;
                if let Err(e) = unsafe { RegisterHotKey(Some(hwnd), id, mods, vk) } {
                    let key = m.with(0x30 + n).to_string();
                    dlog!("hotkey {key} (vk {vk:#x}) for quick paste: {e}");
                    failed.get_or_insert_with(|| strings::hotkey_failed_toast(&key, strings::HOTKEY_QUICK_PASTE));
                }
            }
        }
        if failed.is_none() {
            dlog!("hotkeys {m}+1 to 9 for quick paste");
        }
        failed
    }

    /// Makes `new` the settings in effect. `first`: at startup, when every
    /// part is applied even if unchanged. Returns notes on what failed, for
    /// the caller's toast.
    pub(super) fn apply_settings(&mut self, hwnd: HWND, new: Settings, first: bool) -> Vec<String> {
        let mut notes = Vec::new();
        let old = std::mem::replace(&mut self.settings, new);
        let s = &self.settings;
        hook::set_trigger(s.trigger.vk);
        self.pm.set_preserve(s.preserve_position);
        self.pm.set_formats(s.default_format, s.cycle_formats.clone(), s.revert_format);
        let config = |s: &Settings| worker::Config {
            limits: model::Limits { max_clips: s.max_clips, max_age_days: s.max_age_days },
            store_duplicates: s.store_duplicates,
            skip_private: s.skip_private,
            ignore_apps: s.ignore_apps.clone(),
            ignore_classes: s.ignore_classes.clone(),
            never_record: s.never_record.clone(),
            skip_card_numbers: s.skip_card_numbers,
            sensitive_apps: s.sensitive_apps.clone(),
            sensitive_titles: s.sensitive_titles.clone(),
            sensitive_browser_popups: s.sensitive_browser_popups,
            sensitive_minutes: s.sensitive_minutes,
            keep_days: s.keep_days,
            store_images: s.store_images,
        };
        if first || config(&old) != config(s) {
            self.worker.configure(config(s));
        }
        foreground::set_ignored(&s.ignore_apps, &s.ignore_classes);
        hook::set_win_shortcuts(s.win_shortcuts);
        // Every time: a key that another program had may be free now.
        notes.extend(self.register_hotkeys(hwnd));
        let s = &self.settings;
        // The popups take the new colors the next time they are drawn.
        if crate::theme::set(s.theme, s.preview_theme) && !first {
            crate::theme::apply_open_dialogs();
        }
        if let Some(p) = self.preview.as_mut() {
            p.set_font_size(s.preview_font_size);
        }
        if first || old.run_at_login != s.run_at_login {
            let exe = std::env::current_exe().map_err(|e| e.to_string());
            let data = (self.paths.mode == Mode::Override).then_some(self.paths.root.as_path());
            if let Err(e) = exe.and_then(|exe| startup::apply(s.run_at_login, &exe, data)) {
                dlog!("run at startup: {e}");
                notes.push(strings::startup_failed_toast(&e));
            }
        }
        let s = &self.settings;
        dlog!(
            "settings: trigger {}, max_clips {}, max_age_days {}, keep_session {}, skip private {}, duplicates {}, toast {}, beep {}, \
             ignore {} / {}, win shortcuts {}, never_record {} patterns, cards {}, sensitive {} and {} titles, popups {} ({} min), \
             preserve {}, \
             anchor {}, delay {} ms, format {} (revert {}, Z: {}), hotkeys {}, history {} days (images {}, close after \
             paste {}), run at login {}, editors {} / {}, theme {} (dark {}), preview colors {} (dark {}), preview font {} pt, {} lines, footer {}",
            s.trigger,
            s.max_clips,
            s.max_age_days,
            s.keep_session,
            s.skip_private,
            s.store_duplicates,
            s.copy_toast,
            s.copy_beep,
            s.ignore_apps.join(","),
            s.ignore_classes.join(","),
            s.win_shortcuts,
            // The patterns themselves may say what they hide: not logged.
            s.never_record.len(),
            s.skip_card_numbers,
            s.sensitive_apps.join(","),
            // Like the patterns, the titles may say what they hide.
            s.sensitive_titles.len(),
            s.sensitive_browser_popups,
            s.sensitive_minutes,
            s.preserve_position,
            s.preview_anchor.name(),
            s.preview_delay_ms,
            s.default_format.map_or(crate::formats::NONE_ID, Format::id),
            s.revert_format,
            s.cycle_formats.iter().map(|f| f.id()).collect::<Vec<_>>().join(","),
            settings::hotkeys(s).map(|(_, h)| crate::hotkey::hotkey_text(h)).join(","),
            s.keep_days,
            s.store_images,
            s.close_after_paste,
            s.run_at_login,
            s.text_editor,
            s.image_editor,
            s.theme.name(),
            crate::theme::is_dark(),
            crate::theme::preview_name(s.preview_theme),
            crate::theme::popups_dark(),
            s.preview_font_size,
            s.preview_lines,
            s.preview_footer
        );
        notes
    }

    /// Reads the settings file again and applies it if it has no errors.
    /// `quiet`: no toast when all is well (the file wasn't touched).
    pub(super) fn reload_settings(&mut self, hwnd: HWND, quiet: bool) {
        let path = self.paths.settings_file();
        self.settings_stamp = settings::stamp(&path);
        let text = match settings::read_file(&path) {
            Ok(t) => t.unwrap_or_default(),
            Err(e) => {
                dlog!("settings: {e}");
                let msg = strings::settings_rejected_toast(&e, 0);
                self.show_toast(hwnd, &msg, ERROR_TOAST_MS);
                return;
            }
        };
        // A key that is gone gets its default back.
        let loaded = settings::parse(&text, &Settings::default());
        for p in loaded.warnings.iter().chain(&loaded.errors) {
            dlog!("settings file, {p}");
        }
        if let Some(first) = loaded.errors.first() {
            let msg = strings::settings_rejected_toast(&first.to_string(), loaded.errors.len() - 1);
            self.show_toast(hwnd, &msg, ERROR_TOAST_MS);
            return;
        }
        let mut notes = self.apply_settings(hwnd, loaded.settings, false);
        if let Some(w) = loaded.warnings.first() {
            notes.insert(0, strings::settings_warning_toast(&w.to_string(), loaded.warnings.len() - 1));
        }
        if !notes.is_empty() {
            let msg = format!("{}\n{}", strings::TOAST_SETTINGS_RELOADED, notes.join("\n"));
            self.show_toast(hwnd, &msg, ERROR_TOAST_MS);
        } else if !quiet {
            self.show_toast(hwnd, strings::TOAST_SETTINGS_RELOADED, TOAST_MS * 2);
        }
    }

    /// Saves `new` to the file (keeping its comments) and applies it.
    pub(super) fn save_settings(&mut self, hwnd: HWND, new: Settings) {
        let path = self.paths.settings_file();
        if let Err(e) = settings::write_file(&path, &new) {
            dlog!("settings: cannot save: {e}");
            self.show_toast(hwnd, &strings::settings_save_failed(&e), ERROR_TOAST_MS);
        }
        // Our own write isn't a change to reload.
        self.settings_stamp = settings::stamp(&path);
        let notes = self.apply_settings(hwnd, new, false);
        if !notes.is_empty() {
            self.show_toast(hwnd, &notes.join("\n"), ERROR_TOAST_MS);
        }
    }

    pub(super) fn set_enabled(&mut self, hwnd: HWND, on: bool) {
        if on == self.enabled {
            return;
        }
        if !on {
            self.abort_pm(hwnd, "disabled");
        }
        self.enabled = on;
        hook::set_enabled(on);
        // Quick paste's keys go back to the programs while disabled.
        let note = self.register_quick_paste(hwnd);
        self.update_tip();
        dlog!("{}", if on { "enabled" } else { "disabled" });
        let text = if on { strings::TOAST_ENABLED } else { strings::TOAST_DISABLED };
        let text = note.map_or_else(|| text.to_string(), |n| format!("{text}\n{n}"));
        self.show_toast(hwnd, &text, ERROR_TOAST_MS);
    }
}

/// The settings at startup. Writes the commented default file on the first
/// run. With errors in the file, the wrong values keep their defaults; the
/// third value is a note to show about that, or about unknown keys.
pub(super) fn load_settings(paths: &Paths) -> (Settings, Stamp, Option<String>) {
    let path = paths.settings_file();
    let defaults = Settings::default();
    let text = match settings::read_file(&path) {
        Ok(Some(t)) => t,
        Ok(None) => {
            match settings::write_file(&path, &defaults) {
                Ok(()) => dlog!("settings: wrote the default file {}", path.display()),
                Err(e) => dlog!("settings: cannot write the default file {}: {e}", path.display()),
            }
            return (defaults, settings::stamp(&path), None);
        }
        Err(e) => {
            dlog!("settings: {e}");
            return (defaults, settings::stamp(&path), Some(strings::settings_defaults_toast(&e, 0, true)));
        }
    };
    let loaded = settings::parse(&text, &defaults);
    for p in loaded.errors.iter().chain(&loaded.warnings) {
        dlog!("settings file, {p}");
    }
    let note = match (loaded.errors.first(), loaded.warnings.first()) {
        (Some(e), _) => Some(strings::settings_defaults_toast(&e.to_string(), loaded.errors.len() - 1, !loaded.parsed)),
        (None, Some(w)) => Some(strings::settings_warning_toast(&w.to_string(), loaded.warnings.len() - 1)),
        (None, None) => None,
    };
    (loaded.settings, settings::stamp(&path), note)
}
