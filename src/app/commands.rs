//! The tray menu and its commands, History and the Channel Organizer's
//! requests, and the tools: export, tags, edit, Hold clip, File Explorer.

use super::*;

impl App {
    /// E: clip `index` to a new file in the Documents folder.
    pub(super) fn export(&mut self, hwnd: HWND, index: usize) {
        let Some((id, kind)) = self.clips().get(index).map(|c| (c.id, c.kind)) else { return };
        let saved = self.clip_payload(id).and_then(|p| {
            let (ext, bytes) = capture::export_bytes(kind, &p).ok_or(strings::EXPORT_NOTHING)?;
            export_file(ext, &bytes)
        });
        match saved {
            Ok(path) => {
                dlog!("clip {id} exported");
                let text = strings::exported_toast(&self.ch().name, index + 1, &path.display().to_string());
                self.show_toast(hwnd, &text, ERROR_TOAST_MS);
            }
            Err(e) => {
                dlog!("export: {e}");
                self.show_toast(hwnd, &strings::export_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }

    /// T: the Tags dialog for clip `index`, once the app state is released.
    pub(super) fn tag_request(&mut self, hwnd: HWND, index: usize) -> Option<Deferred> {
        if self.modal {
            self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS);
            return None;
        }
        let c = self.clips().get(index)?;
        Some(Deferred::Tag {
            id: c.id,
            header: strings::pm_header(&self.ch().name, index + 1, self.clips().len()),
            tags: c.tags.clone(),
            target: unsafe { GetForegroundWindow() },
        })
    }

    pub(super) fn set_tags(&mut self, hwnd: HWND, id: i64, tags: String) {
        let Some((ch, i)) = self.find(id) else { return };
        let c = &mut self.channels[ch as usize].clips[i];
        if c.tags == tags {
            return;
        }
        c.tags = tags.clone();
        let toast = if tags.is_empty() { strings::TOAST_TAGS_REMOVED } else { strings::TOAST_TAGS_SAVED };
        self.worker.set_tags(id, tags);
        self.show_toast(hwnd, toast, TOAST_MS * 2);
    }

    /// What clip `id` puts in its editor's file: whether it is a picture,
    /// and the bytes (UTF-8 text, or a PNG).
    pub(super) fn clip_edit_bytes(&mut self, id: i64) -> Result<(bool, Vec<u8>), String> {
        let (ch, i) = self.find(id).ok_or(strings::EDIT_GONE)?;
        let kind = self.channels[ch as usize].clips[i].kind;
        if kind == Kind::Files {
            return Err(strings::EDIT_FILES.into());
        }
        let p = self.clip_payload(id)?;
        if kind == Kind::Image {
            let png = p.formats.into_iter().find(|(n, _)| n == capture::FMT_PNG).ok_or(strings::EDIT_NOTHING)?.1;
            return Ok((true, png));
        }
        let text = p.text.ok_or(strings::EDIT_NOTHING)?;
        Ok((false, text_file_bytes(&text)))
    }

    /// Writes `content` to the target's file. The editor starts once the app
    /// state is released (`launch_edit`).
    pub(super) fn prepare_edit(
        &mut self,
        target: edit::Target,
        content: Result<(bool, Vec<u8>), String>,
        what: String,
    ) -> Result<EditStart, String> {
        let (image, bytes) = content?;
        let path = self.edits.prepare(target, image, &bytes)?;
        let s = &self.settings;
        let editor = if image { s.image_editor.clone() } else { s.text_editor.clone() };
        Ok(EditStart { target, path, image, editor, what })
    }

    pub(super) fn edit_failed(&mut self, hwnd: HWND, e: &str) {
        dlog!("edit: {e}");
        self.show_toast(hwnd, &strings::edit_failed_toast(e), ERROR_TOAST_MS);
    }

    /// The edit timer: saved files go to the worker.
    pub(super) fn poll_edits(&mut self, hwnd: HWND) {
        for s in self.edits.poll() {
            match s.target {
                edit::Target::Clip(id) => self.worker.edit_clip(id, s.path, s.image),
                edit::Target::History(id) => self.worker.edit_history(id, s.path),
            }
        }
        if self.edits.is_empty() {
            unsafe {
                let _ = KillTimer(Some(hwnd), TIMER_EDIT);
            }
        }
    }

    /// An edited clip was saved: it keeps its place.
    pub(super) fn edited(&mut self, hwnd: HWND, meta: ClipMeta) {
        let id = meta.id;
        if let Some((ch, i)) = self.find(id) {
            self.channels[ch as usize].clips[i] = meta;
        }
        if matches!(self.thumb, Some((t, _)) if t == id) {
            self.thumb = None;
        }
        if self.synced_clip == Some(id) {
            // The clipboard holds the old version: paste mode writes the new one.
            self.synced_clip = None;
        }
        self.show_toast(hwnd, strings::TOAST_EDITED, TOAST_MS * 2);
    }

    /// Hold clip (Action Mode B, its hotkey): copies the selection in the
    /// window in front; the copy is shown, not recorded.
    pub(super) fn hold(&mut self, hwnd: HWND) {
        if self.pm.is_active() || self.prompt.is_some() {
            return;
        }
        dlog!("hold: sending Ctrl+C");
        self.hold_pending = true;
        unsafe { SetTimer(Some(hwnd), TIMER_HOLD, HOLD_WAIT_MS, None) };
        let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
        if let Err(e) = paste::send_ctrl(0x43, ctrl_down) {
            self.hold_pending = false;
            dlog!("hold: {e}");
            self.show_toast(hwnd, &strings::copy_failed(&e), ERROR_TOAST_MS);
        }
    }

    /// Puts text on the clipboard and records it as a copy.
    pub(super) fn copy_text(&mut self, hwnd: HWND, text: &str) -> Result<(), String> {
        self.put_text(hwnd, text)?;
        self.worker.capture(Target { own: true, ..self.capture_target() });
        Ok(())
    }

    /// Copy file contents: an image file as a picture, else its text.
    pub(super) fn copy_file(&mut self, hwnd: HWND, path: &str) -> Result<(), String> {
        if capture::is_image_file(path) {
            let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
            let png = imaging::decode(&bytes).and_then(|px| imaging::encode_png(&px))?;
            let p = crate::store::Payload { text: None, formats: vec![(capture::FMT_PNG.to_string(), png)] };
            clipboard::write_payload(Some(hwnd), &p)?;
        } else {
            let text = edit::read_text_file(std::path::Path::new(path))?;
            clipboard::write(Some(hwnd), &[(capture::CF_UNICODETEXT, &clipboard::text_bytes(&text))])?;
        }
        self.synced_seq = clipboard::own_seq();
        self.synced_clip = None;
        self.synced_format = None;
        self.worker.capture(Target { own: true, ..self.capture_target() });
        Ok(())
    }

    /// What File Explorer answered (`explorer_query`), onto the clipboard.
    pub(super) fn copy_from_explorer(&mut self, hwnd: HWND, what: FromExplorer, got: Result<Vec<String>, String>) {
        let done = got.and_then(|paths| match (what, paths.as_slice()) {
            (_, []) => Err(strings::NOTHING_SELECTED.to_string()),
            (FromExplorer::FileData, [one]) => self.copy_file(hwnd, one),
            (FromExplorer::FileData, _) => Err(strings::ONE_FILE.to_string()),
            _ => self.copy_text(hwnd, &paths.join("\r\n")),
        });
        if let Err(e) = done {
            dlog!("copy from explorer ({what:?}): {e}");
            let text = if what == FromExplorer::FileData {
                strings::copy_file_failed(&e)
            } else {
                strings::copy_path_failed(&e)
            };
            self.show_toast(hwnd, &text, ERROR_TOAST_MS);
        }
    }

    /// A change the Organizer asks for (not Edit, Paste: see `OrgHost`).
    pub(super) fn organizer_request(&mut self, hwnd: HWND, r: organizer_dlg::Request) -> Result<(), String> {
        use organizer_dlg::Request as R;
        let n = self.count();
        match r {
            R::NewChannel(name) => {
                let id = self.new_channel();
                self.set_channel_name(id, &name);
            }
            R::RenameChannel(ch, name) if ch < n => self.set_channel_name(ch, &name),
            R::DeleteChannel(ch) if ch > 0 && ch < n => {
                let gone = self.channels.remove(ch as usize);
                let ids: Vec<i64> = gone.clips.iter().map(|m| m.id).collect();
                self.worker.delete_channel(ch);
                self.forget(&ids);
                let shift = |c: u32| if c > ch { c - 1 } else { c };
                self.active = if self.active == ch { DEFAULT_CHANNEL } else { shift(self.active) };
                self.pit_return = self.pit_return.filter(|&c| c != ch).map(shift);
                self.pm.forget_channels();
                dlog!("organizer: channel {ch} deleted with {} clips", ids.len());
            }
            R::SwapChannels(a, b) if a > 0 && b > 0 && a < n && b < n && a.abs_diff(b) == 1 => {
                self.channels.swap(a as usize, b as usize);
                self.worker.swap_channels(a, b);
                self.active = swapped(self.active, a, b);
                self.pit_return = self.pit_return.map(|c| swapped(c, a, b));
                self.pm.forget_channels();
            }
            R::SetActive(ch) if ch < n => {
                self.pit_return = None;
                self.active = ch;
                dlog!("organizer: channel {ch} is active");
            }
            R::SetLimits(ch, l) if ch == DEFAULT_CHANNEL => {
                // Channel 0's limits are the settings: saved, and the worker
                // applies them.
                let new = Settings { max_clips: l.max_clips, max_age_days: l.max_age_days, ..self.settings.clone() };
                self.save_settings(hwnd, new);
            }
            R::SetLimits(ch, l) if ch < n => {
                self.channels[ch as usize].limits = l;
                self.worker.set_limits(ch, l);
            }
            R::SetOrder(ch, ids) if ch < n => {
                model::sort_by_ids(&mut self.channels[ch as usize].clips, &ids);
                self.worker.set_order(ch, ids);
            }
            R::MoveClip { id, to, copy } => self.move_or_copy(hwnd, id, to, copy),
            R::Delete(id) => self.delete_id(id),
            R::ToClipboard(id) => self.put_on_clipboard(hwnd, id, None)?,
            R::Join(ch, ids) if ch < n => {
                let mut parts = Vec::with_capacity(ids.len());
                for id in ids {
                    parts.push(self.clip_payload(id)?.text.unwrap_or_default());
                }
                self.add_text_clip(ch, &model::join_texts(&parts));
            }
            R::NewClip(ch, text) if ch < n => self.add_text_clip(ch, &text),
            R::OpenInPasteMode(id) if self.find(id).is_some() => self.org_open_pm = Some(id),
            r => return Err(format!("not possible now: {r:?}")),
        }
        self.update_tip();
        Ok(())
    }
}

/// UTF-8 with a BOM, so editors that would guess another code page don't.
pub(super) fn text_file_bytes(text: &str) -> Vec<u8> {
    let mut v = vec![0xEF, 0xBB, 0xBF];
    v.extend_from_slice(text.as_bytes());
    v
}

/// Starts the editor of a prepared edit, with the app state released (the
/// shell may run a message loop), and watches its file.
pub(super) fn launch_edit(hwnd: HWND, s: EditStart) {
    let launched = edit::launch(&s.editor, &s.path);
    with_app(|a| match launched {
        Ok(process) => {
            a.edits.watch(s.target, s.path, s.image, process);
            unsafe { SetTimer(Some(hwnd), TIMER_EDIT, EDIT_POLL_MS, None) };
            a.show_toast(hwnd, &strings::edit_started_toast(&s.what, &s.editor), ERROR_TOAST_MS);
        }
        Err(e) => a.edit_failed(hwnd, &e),
    });
}

/// Asks File Explorer `w` for paths: the selected ones, or its folder's.
/// Outside the app state: COM calls into Explorer run a message loop.
pub(super) fn explorer_query(w: HWND, what: FromExplorer) -> Result<Vec<String>, String> {
    if explorer::kind(w).is_none() {
        return Err(strings::EXPLORER_ONLY.into());
    }
    match what {
        FromExplorer::Folder => explorer::folder_path(w)?.map(|f| vec![f]).ok_or_else(|| strings::NO_FOLDER.into()),
        _ => explorer::selected_paths(w),
    }
}

/// The app's side of the Channel Organizer. Its calls come from the
/// Organizer's modal loop, with the app state released.
pub(super) struct OrgHost {
    pub(super) hwnd: HWND,
}

impl organizer_dlg::Host for OrgHost {
    fn snapshot(&mut self) -> organizer_dlg::Snapshot {
        with_app(|a| organizer_dlg::Snapshot {
            channels: a.channels.iter().map(|c| (c.name.clone(), c.clips.clone())).collect(),
            limits: (0..a.count()).map(|ch| a.limits(ch)).collect(),
            active: a.active,
        })
        .unwrap_or_default()
    }

    fn payload(&mut self, id: i64) -> Result<crate::store::Payload, String> {
        with_app(|a| a.clip_payload(id)).unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))
    }

    fn search_texts(&mut self) -> Vec<(i64, String)> {
        with_app(|a| {
            a.reader()
                .and_then(|r| r.search_texts().map_err(|e| e.to_string()))
                .inspect_err(|e| dlog!("organizer: {e}"))
                .unwrap_or_default()
        })
        .unwrap_or_default()
    }

    fn format_sizes(&mut self, id: i64) -> Result<Vec<(String, u64)>, String> {
        with_app(|a| {
            a.reader()?
                .format_sizes(id)
                .map_err(|e| format!("cannot read the clip: {e}"))?
                .ok_or_else(|| "the clip is no longer stored".to_string())
        })
        .unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))
    }

    fn act(&mut self, r: organizer_dlg::Request) -> Result<(), String> {
        use organizer_dlg::Request as R;
        let hwnd = self.hwnd;
        dlog!("organizer: {r:?}");
        match r {
            R::Edit(id) => {
                let start = with_app(|a| {
                    let (ch, i) = a.find(id).ok_or(strings::EDIT_GONE)?;
                    let what = strings::edit_clip_name(a.name(ch), i + 1);
                    let content = a.clip_edit_bytes(id);
                    a.prepare_edit(edit::Target::Clip(id), content, what)
                })
                .unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))?;
                launch_edit(hwnd, start);
                Ok(())
            }
            R::Paste(id) => {
                let target = foreground::last_other().ok_or(strings::NO_PASTE_TARGET)?;
                with_app(|a| a.put_on_clipboard(hwnd, id, None)).unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))?;
                foreground::give_back(target);
                paste::send_ctrl_v(false)
            }
            r => with_app(|a| a.organizer_request(hwnd, r)).unwrap_or_else(|| Err(strings::TOAST_BUSY.into())),
        }
    }
}

/// The user's Documents folder.
pub(super) fn documents_folder() -> Result<std::path::PathBuf, String> {
    use windows::Win32::System::Com::CoTaskMemFree;
    use windows::Win32::UI::Shell::{FOLDERID_Documents, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
    unsafe {
        let p = SHGetKnownFolderPath(&FOLDERID_Documents, KF_FLAG_DEFAULT, None)
            .map_err(|e| format!("cannot find the Documents folder: {e}"))?;
        let path = p.to_string().map_err(|e| e.to_string());
        CoTaskMemFree(Some(p.0 as *const _));
        Ok(std::path::PathBuf::from(path?))
    }
}

/// Writes an exported clip or history entry to the Documents folder.
pub(crate) fn export_file(ext: &str, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    write_export(&documents_folder()?, ext, bytes)
}

/// Writes `bytes` to the first free "Clipjump Rust export N.ext" in `dir`.
pub(super) fn write_export(dir: &std::path::Path, ext: &str, bytes: &[u8]) -> Result<std::path::PathBuf, String> {
    use std::io::Write;
    for n in 1..10_000 {
        let path = dir.join(format!("{}.{ext}", strings::export_name(n)));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
            Ok(mut f) => {
                return f.write_all(bytes).map(|()| path).map_err(|e| e.to_string());
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(format!("{}: {e}", path.display())),
        }
    }
    Err("too many exported clips in the Documents folder".into())
}

/// Tray callback, `NOTIFYICON_VERSION_4` layout: the event is in LOWORD(lParam),
/// the anchor point in wParam.
pub(super) fn on_tray(hwnd: HWND, wparam: WPARAM, lparam: LPARAM) {
    let event = (lparam.0 as u32) & 0xFFFF;
    let pt = POINT { x: (wparam.0 & 0xFFFF) as u16 as i16 as i32, y: ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32 };
    match event {
        WM_CONTEXTMENU => {
            let state = with_app(|a| {
                let key = |h: Option<Hotkey>| h.map(|h| h.to_string());
                let s = &a.settings;
                MenuState {
                    enabled: a.enabled,
                    run_at_login: s.run_at_login,
                    incognito: a.incognito,
                    action_mode_key: key(s.action_mode_key),
                    history_key: key(s.history_key),
                    organizer_key: key(s.organizer_key),
                    incognito_key: key(s.incognito_key),
                    disable_key: key(s.disable_key),
                }
            });
            if let Some(cmd) = state.and_then(|state| Tray::show_menu(hwnd, pt, state)) {
                run_command(hwnd, cmd);
            }
        }
        WM_LBUTTONDBLCLK | NIN_KEYSELECT => run_command(hwnd, Command::About),
        _ => {}
    }
}

pub(super) fn run_command(hwnd: HWND, cmd: Command) {
    dlog!("command {cmd:?}");
    match cmd {
        Command::About => {
            let ctx = with_app(|a| {
                if a.about_open {
                    None
                } else {
                    a.about_open = true;
                    Some((a.hinst, a.paths.clone()))
                }
            })
            .flatten();
            if let Some((hinst, paths)) = ctx {
                about::show(hinst, &paths, hwnd);
                with_app(|a| a.about_open = false);
            }
        }
        Command::Settings => {
            if settings_dlg::focus_if_open() {
                return;
            }
            // max_clips and max_age_days limit channel 0; fewer days delete
            // history entries.
            let Some((hinst, current, clips, history)) = with_app(|a| {
                let history = a
                    .reader()
                    .and_then(|r| r.history_times().map_err(|e| e.to_string()))
                    .inspect_err(|e| dlog!("history: {e}"))
                    .unwrap_or_default();
                (a.hinst, a.settings.clone(), a.channels[DEFAULT_CHANNEL as usize].clips.clone(), history)
            }) else {
                return;
            };
            if let Choice::Save(new) = settings_dlg::show(hinst, &current, &clips, &history) {
                with_app(|a| a.save_settings(hwnd, *new));
            }
        }
        Command::CheckUpdates => {
            // Only now, when asked: nothing checks at startup (decision 22).
            with_app(|a| {
                if !a.update_checking {
                    a.update_checking = true;
                    update::start(hwnd, WM_APP_UPDATE);
                }
                a.show_toast(hwnd, strings::TOAST_CHECKING_UPDATES, TOAST_MS);
            });
        }
        Command::OpenDataFolder => {
            if let Some(dir) = with_app(|a| a.paths.data_dir()) {
                let _ = std::fs::create_dir_all(&dir);
                if let Err(e) = launch::open(&dir.to_string_lossy(), None) {
                    with_app(|a| {
                        a.show_toast(hwnd, &strings::open_failed_toast("the data folder", &e), ERROR_TOAST_MS)
                    });
                }
            }
        }
        Command::RunAtStartup => {
            with_app(|a| {
                let new = Settings { run_at_login: !a.settings.run_at_login, ..a.settings.clone() };
                a.save_settings(hwnd, new);
            });
        }
        Command::ToggleEnabled => {
            with_app(|a| a.set_enabled(hwnd, !a.enabled));
        }
        Command::ActionMode => {
            with_app(|a| a.action_mode(hwnd));
        }
        Command::History => {
            if history_dlg::focus_if_open() {
                return;
            }
            let Some((hinst, db, close, keep_days)) =
                with_app(|a| (a.hinst, a.paths.db_file(), a.settings.close_after_paste, a.settings.keep_days))
            else {
                return;
            };
            if keep_days == 0 {
                with_app(|a| a.show_toast(hwnd, strings::TOAST_NO_HISTORY, ERROR_TOAST_MS));
                return;
            }
            let mut handler = |r: Request| history_request(hwnd, r);
            if let Err(e) = history_dlg::show(hinst, &db, close, &mut handler) {
                dlog!("history: {e}");
                with_app(|a| a.show_toast(hwnd, &strings::history_failed(&e), ERROR_TOAST_MS));
            }
        }
        Command::ToggleIncognito => {
            with_app(|a| a.toggle_incognito(hwnd));
        }
        Command::ClearHistory => clear_history(hwnd),
        Command::DeleteAllClips => delete_all_clips(hwnd),
        Command::Compact => {
            with_app(|a| {
                a.compact_before = upkeep::size_on_disk(&a.paths.db_file());
                a.worker.compact();
                a.show_toast(hwnd, strings::TOAST_COMPACTING, TOAST_MS);
            });
        }
        Command::Backup => backup(hwnd),
        Command::Restore => restore(hwnd),
        Command::Organizer => {
            if organizer_dlg::focus_if_open() {
                return;
            }
            let Some(hinst) = with_app(|a| a.hinst) else { return };
            let mut host = OrgHost { hwnd };
            if let Err(e) = organizer_dlg::show(hinst, &mut host) {
                dlog!("organizer: {e}");
                with_app(|a| a.show_toast(hwnd, &e, ERROR_TOAST_MS));
            }
            // Ctrl+O: paste mode on that clip, in the window that was in front.
            if let Some(id) = with_app(|a| a.org_open_pm.take()).flatten() {
                if let Some(target) = foreground::last_other() {
                    foreground::give_back(target);
                }
                with_app(|a| a.open_pm_on(hwnd, id));
            }
        }
        Command::Exit => unsafe {
            let _ = DestroyWindow(hwnd);
        },
    }
}

/// The tray menu's "Clear history...": asks first, with the count.
fn clear_history(hwnd: HWND) {
    let n = with_app(|a| {
        a.reader()
            .and_then(|r| r.history_stats().map_err(|e| e.to_string()))
            .inspect_err(|e| dlog!("history: {e}"))
            .map_or(0, |(n, _)| n)
    })
    .unwrap_or(0);
    if n == 0 {
        with_app(|a| a.show_toast(hwnd, strings::TOAST_HISTORY_EMPTY, TOAST_MS * 3));
        return;
    }
    // A modal loop: the app state stays released.
    if !ask_yes(hwnd, &strings::confirm_clear_history(n)) {
        return;
    }
    with_app(|a| {
        a.worker.clear_history();
        a.show_toast(hwnd, strings::TOAST_HISTORY_CLEARED, TOAST_MS * 3);
    });
}

/// The tray menu's "Delete all clips...": every clip of every channel,
/// fixed ones too, after asking. The channels stay.
fn delete_all_clips(hwnd: HWND) {
    let Some((clips, channels, fixed)) = with_app(|a| {
        let all = || a.channels.iter().flat_map(|c| &c.clips);
        (all().count(), a.channels.iter().filter(|c| !c.clips.is_empty()).count(), all().filter(|m| m.fixed).count())
    }) else {
        return;
    };
    if clips == 0 {
        with_app(|a| a.show_toast(hwnd, strings::TOAST_NO_CLIPS, TOAST_MS * 3));
        return;
    }
    if !ask_yes(hwnd, &strings::confirm_delete_all(clips, channels, fixed)) {
        return;
    }
    with_app(|a| {
        if a.pm.is_active() {
            a.abort_pm(hwnd, "all clips deleted");
        }
        let mut ids = Vec::new();
        for ch in 0..a.count() {
            ids.extend(a.channels[ch as usize].clips.drain(..).map(|m| m.id));
            a.pm.channel_cleared(ch);
        }
        a.worker.clear_all();
        a.forget(&ids);
        a.update_tip();
        dlog!("all {} clips deleted (tray menu)", ids.len());
        a.show_toast(hwnd, &strings::all_clips_deleted_toast(ids.len()), TOAST_MS * 3);
    });
}

/// A message box in front of everything, for Maintenance.
fn notice(hwnd: HWND, text: &str, warning: bool) {
    use windows::Win32::UI::WindowsAndMessaging::{
        MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST,
    };
    let icon = if warning { MB_ICONWARNING } else { MB_ICONINFORMATION };
    crate::dlg::message(hwnd, text, strings::CLEAR_TITLE, MB_OK | icon | MB_SETFOREGROUND | MB_TOPMOST);
}

/// Whether two paths name the same file (case and `..` aside).
fn same_file(a: &std::path::Path, b: &std::path::Path) -> bool {
    let norm = |p: &std::path::Path| {
        std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().to_lowercase()
    };
    norm(a) == norm(b)
}

/// Maintenance > "Back up...": asks where, then the worker copies the
/// database there (`VACUUM INTO`).
fn backup(hwnd: HWND) {
    if !upkeep::can_backup() {
        notice(hwnd, &strings::backup_needs(&store::sqlite::version().unwrap_or_default()), true);
        return;
    }
    let folder = documents_folder().ok();
    let today = crate::list::local_time(worker::now_utc_ms());
    let name = strings::backup_name(today.get(..10).unwrap_or("today"));
    // A modal loop: the app state stays released.
    let Some(to) = file_dlg::save(None, folder.as_deref(), &name) else { return };
    with_app(|a| {
        if same_file(&to, &a.paths.db_file()) {
            a.show_toast(hwnd, &strings::backup_failed("that is the database itself"), ERROR_TOAST_MS);
            return;
        }
        a.worker.backup(to);
    });
}

/// Maintenance > "Restore...": a backup is checked, then, after asking, put
/// next to the database for the next start, and Clipjump Rust restarts.
fn restore(hwnd: HWND) {
    if !upkeep::can_backup() {
        notice(hwnd, &strings::backup_needs(&store::sqlite::version().unwrap_or_default()), true);
        return;
    }
    let Some(db) = with_app(|a| a.paths.db_file()) else { return };
    let folder = documents_folder().ok();
    let Some(from) = file_dlg::open(None, folder.as_deref()) else { return };
    let name = from.file_name().map_or_else(|| from.display().to_string(), |n| n.to_string_lossy().into_owned());
    if same_file(&from, &db) {
        notice(hwnd, &strings::restore_refused(&name, "it is the database in use"), true);
        return;
    }
    let info = match upkeep::inspect(&from) {
        Ok(i) => i,
        Err(e) => {
            dlog!("restore: {e}");
            notice(hwnd, &strings::restore_refused(&name, &e.to_string()), true);
            return;
        }
    };
    if !ask_yes(hwnd, &strings::confirm_restore(&name, info)) {
        return;
    }
    if let Err(e) = upkeep::stage_restore(&from, &db) {
        dlog!("restore: {e}");
        notice(hwnd, &strings::restore_failed(&e.to_string()), true);
        return;
    }
    dlog!("restore: {} clips staged; restarting", info.clips);
    restart(hwnd);
}

/// Starts a new copy, which waits for this one to end (`--after`), and
/// exits. With UI access the new copy is started through File Explorer
/// (`launch`), as Windows wants for that exe.
fn restart(hwnd: HWND) {
    let Some((root, data)) = with_app(|a| (a.paths.root.clone(), a.paths.mode == Mode::Override)) else { return };
    let started = std::env::current_exe().map_err(|e| e.to_string()).and_then(|exe| {
        let mut params = format!("--after {}", std::process::id());
        if crate::logger::enabled() {
            params.push_str(" --debug");
        }
        if data {
            params.push_str(&format!(" --data \"{}\"", root.display()));
        }
        launch::open(&exe.to_string_lossy(), Some(&params))
    });
    match started {
        Ok(()) => unsafe {
            let _ = DestroyWindow(hwnd);
        },
        Err(e) => {
            dlog!("restart: {e}");
            notice(hwnd, &strings::restart_failed(&e), true);
        }
    }
}

/// A Yes/No question (No is the default) in front of everything.
fn ask_yes(hwnd: HWND, text: &str) -> bool {
    use windows::Win32::UI::WindowsAndMessaging::{
        IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
    };
    let flags = MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND | MB_TOPMOST;
    crate::dlg::message(hwnd, text, strings::CLEAR_TITLE, flags) == IDYES.0
}

/// What the History window asks for. Runs while the window's modal loop
/// is in charge, with the app state released.
pub(super) fn history_request(hwnd: HWND, r: Request) -> Result<(), String> {
    match r {
        Request::Paste(p) => {
            let target = foreground::last_other().ok_or(strings::NO_PASTE_TARGET)?;
            // Not a recorded clip: paste mode shows it as the clipboard.
            clipboard::write_payload(Some(hwnd), p)?;
            foreground::give_back(target);
            paste::send_ctrl_v(false)
        }
        Request::Copy(p) => {
            clipboard::write_payload(Some(hwnd), p)?;
            // Recorded like a copy made in another program.
            with_app(|a| a.worker.capture(Target { own: true, ..a.capture_target() }));
            Ok(())
        }
        Request::Hold(p) => {
            clipboard::write_payload(Some(hwnd), p)?;
            with_app(|a| a.worker.capture(Target { own: true, hold: true, ..a.capture_target() }));
            Ok(())
        }
        Request::Edit(id, text) => {
            let start = with_app(|a| {
                let content = Ok((false, text_file_bytes(text)));
                a.prepare_edit(edit::Target::History(id), content, strings::EDIT_HISTORY_NAME.to_string())
            })
            .unwrap_or_else(|| Err(strings::TOAST_BUSY.into()))?;
            launch_edit(hwnd, start);
            Ok(())
        }
        Request::Delete(ids) => {
            with_app(|a| a.worker.delete_history(ids));
            Ok(())
        }
        Request::Clear => {
            with_app(|a| a.worker.clear_history());
            Ok(())
        }
    }
}

/// Shows a finished update check's result, with the app state released, unless
/// paste mode, a search, a prompt or a modal dialog is open: then a timer
/// tries again.
pub(super) fn show_update(hwnd: HWND) {
    let ready = with_app(|a| {
        if a.pm.is_active() || a.prompt.is_some() || a.search.is_some() || a.modal {
            unsafe { SetTimer(Some(hwnd), TIMER_UPDATE_SHOW, UPDATE_SHOW_MS, None) };
            return None;
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_UPDATE_SHOW);
        }
        a.update_result.take().map(|o| (a.hinst, o))
    })
    .flatten();
    if let Some((hinst, outcome)) = ready {
        update::show(hinst, &outcome);
    }
}

impl App {
    /// A command from the command line (`remote`); returns its exit code.
    pub(super) fn remote(&mut self, hwnd: HWND, cmd: remote::Command) -> i32 {
        use remote::{Channel as Ch, Command as Cmd};
        let busy = self.pm.is_active() || self.search.is_some() || self.prompt.is_some();
        let channel = |a: &App, c: Ch| match c {
            Ch::Active => Some(a.active),
            Ch::Id(n) => (n < a.count()).then_some(n),
        };
        match cmd {
            Cmd::Paste { channel: c, n } => {
                if busy || !self.enabled || self.locked {
                    return remote::NOT_NOW;
                }
                let Some(ch) = channel(self, c) else { return remote::NOT_FOUND };
                let Some(clip) = self.channels[ch as usize].clips.get(n as usize - 1) else {
                    return remote::NOT_FOUND;
                };
                let (id, kind) = (clip.id, clip.kind);
                let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
                match self.put_on_clipboard(hwnd, id, pastemode::quick_format(self.settings.default_format, kind)) {
                    Ok(()) => {
                        self.send_paste(hwnd, ctrl_down);
                        remote::OK
                    }
                    Err(e) => {
                        dlog!("command line: paste: {e}");
                        remote::FAILED
                    }
                }
            }
            Cmd::Add(text) => {
                let text = text.unwrap_or_default();
                if !self.enabled {
                    return remote::NOT_NOW;
                }
                if text.is_empty() {
                    return remote::BAD_ARGS;
                }
                self.add_text_clip(self.active, &text);
                remote::OK
            }
            Cmd::SwitchTo(n) => {
                if busy {
                    return remote::NOT_NOW;
                }
                if n > self.count() {
                    return remote::NOT_FOUND;
                }
                self.action_channel(hwnd, n);
                remote::OK
            }
            Cmd::Clear { channel: c, fixed_too } => {
                if busy {
                    return remote::NOT_NOW;
                }
                let Some(ch) = channel(self, c) else { return remote::NOT_FOUND };
                self.clear_channel(hwnd, ch, fixed_too);
                remote::OK
            }
        }
    }

    /// Stores `text` as a new clip of `channel`, as `--add`, the Organizer's
    /// New clip and Join do: the checks of a copy apply (never_record, a
    /// duplicate), but it isn't added to the history, since nothing was copied.
    pub(super) fn add_text_clip(&mut self, channel: u32, text: &str) {
        let clip = capture::text_clip(text, worker::now_utc_ms());
        dlog!("a text of {} characters stored in channel {channel}", text.chars().count());
        self.worker.store(Box::new(clip), channel, 0, false);
    }
}
