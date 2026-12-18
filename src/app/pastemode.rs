//! Paste mode: the hook's events, the preview, and the paste itself.

use super::*;

impl App {
    pub(super) fn on_hook(&mut self, hwnd: HWND, ev: usize, arg: isize) -> Option<Deferred> {
        match ev {
            EV_TRIGGER => {
                self.open_pm(hwnd, None);
                None
            }
            EV_KEY => {
                let key = key_for_vk(arg as u32, self.settings.trigger.vk)?;
                let step = self.pm.key(key)?;
                self.on_step(hwnd, step)
            }
            EV_RELEASE => {
                // Search-paste mode ends paste mode itself.
                if !self.pm.is_active() || self.search.is_some() {
                    return None;
                }
                let outcome = self.pm.release(arg != 0);
                self.end_pm(hwnd);
                dlog!("paste mode: {outcome:?}");
                self.commit(hwnd, outcome)
            }
            EV_PROMPT_KEY => self.answer_prompt(hwnd, arg as u32),
            EV_WIN_COPY => {
                // win_shortcuts: Win+C or Win+X copies as Ctrl+C or Ctrl+X
                // would, and the copy is recorded.
                self.native_copy = None;
                let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
                if let Err(e) = paste::send_ctrl(arg as u16, ctrl_down) {
                    dlog!("win shortcut: {e}");
                }
                None
            }
            EV_NATIVE_COPY => {
                self.native_copy = Some(unsafe { GetTickCount() });
                None
            }
            _ => None,
        }
    }

    /// Opens paste mode on the active channel, on clip `at` if given (the
    /// Organizer's Ctrl+O), else where it starts.
    pub(super) fn open_pm(&mut self, hwnd: HWND, at: Option<usize>) {
        self.pm.abort();
        // Paste mode takes the popup: a prompt closes as with Esc.
        if self.prompt.is_some() {
            self.answer_prompt(hwnd, VK_ESCAPE);
        }
        // Something unrecorded, unless there is nothing to paste at all.
        let live =
            at.is_none() && clipboard::sequence_number() != self.synced_seq && clipboard::offered() != Offered::Nothing;
        let mut view = self.pm.start(self.active, self.clips().len(), live);
        if let Some(i) = at {
            view = self.pm.select(i).unwrap_or(view);
        }
        dlog!("paste mode: open on {:?} of {} clips in channel {}", view.entry, self.clips().len(), self.active);
        self.pm_anchor = self.preview_anchor();
        let delay = self.settings.preview_delay_ms;
        self.pm_shown = delay == 0;
        self.present(view);
        unsafe {
            SetTimer(Some(hwnd), TIMER_PM_POLL, PM_POLL_MS, None);
            if delay > 0 {
                SetTimer(Some(hwnd), TIMER_PREVIEW_DELAY, delay, None);
            }
        }
    }

    /// The Organizer's Open in paste mode: makes the clip's channel active.
    /// With Ctrl still held (Ctrl+O), paste mode opens on the clip, and
    /// releasing Ctrl pastes it; otherwise the next paste mode starts there.
    pub(super) fn open_pm_on(&mut self, hwnd: HWND, id: i64) {
        let Some((ch, i)) = self.find(id) else { return };
        if self.pm.is_active() || self.search.is_some() || !self.enabled {
            return;
        }
        if ch != self.active {
            self.pit_return = None;
            self.active = ch;
            self.update_tip();
        }
        if unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0 {
            hook::set_active();
            self.open_pm(hwnd, Some(i));
        } else {
            self.pm.start_at(ch, i);
            let text = strings::pm_starts_at_toast(self.name(ch), i + 1);
            self.show_toast(hwnd, &text, ERROR_TOAST_MS);
        }
    }

    /// Carries out what a paste-mode key does and shows the new view.
    pub(super) fn on_step(&mut self, hwnd: HWND, step: Step) -> Option<Deferred> {
        let mut view = step.view;
        let mut deferred = None;
        if step.effect != Effect::None {
            dlog!("paste mode: {:?}", step.effect);
        }
        match step.effect {
            Effect::None => {}
            Effect::ToggleFixed(i) => {
                if let Some(c) = self.clips_mut().get_mut(i) {
                    c.fixed = !c.fixed;
                    let (id, fixed) = (c.id, c.fixed);
                    self.worker.set_fixed(id, fixed);
                }
            }
            Effect::MoveToFirst(i) => {
                if let Some(id) = self.clips().get(i).map(|c| c.id) {
                    self.move_to_front_local(self.active, id);
                    self.worker.move_to_front(self.active, id);
                    if let Some(at) = self.clips().iter().position(|c| c.id == id) {
                        view = self.pm.select(at).or(view);
                    }
                }
            }
            Effect::Channel(delta) => {
                let to = model::step_channel(self.active, delta, self.count());
                self.pit_return = None;
                self.active = to;
                self.update_tip();
                view = self.pm.switch(to, self.clips().len()).or(view);
                dlog!("paste mode: channel {to}");
            }
            // Multi-paste: Ctrl is still held, unless it went up just now.
            Effect::Paste(outcome) => self.paste_outcome(hwnd, outcome, hook::is_active()),
            Effect::ToSystem(i) => {
                self.closed_by_key(hwnd);
                self.clip_to_clipboard(hwnd, i);
            }
            Effect::Export(i) => {
                self.closed_by_key(hwnd);
                self.export(hwnd, i);
            }
            Effect::Tag(i) => {
                self.closed_by_key(hwnd);
                deferred = self.tag_request(hwnd, i);
            }
            Effect::Edit(i) => {
                self.closed_by_key(hwnd);
                if let Some(id) = self.clips().get(i).map(|c| c.id) {
                    let what = strings::edit_clip_name(&self.ch().name, i + 1);
                    let content = self.clip_edit_bytes(id);
                    match self.prepare_edit(edit::Target::Clip(id), content, what) {
                        Ok(start) => deferred = Some(Deferred::Edit(start)),
                        Err(e) => self.edit_failed(hwnd, &e),
                    }
                }
            }
            Effect::Search => {
                self.start_search(hwnd);
                view = None;
            }
            Effect::Join { from, to } => {
                let clips = self.clips();
                let note = if to >= clips.len() {
                    Some(strings::PM_JOIN_NO_OLDER)
                } else if clips[from..=to].iter().any(|c| c.kind != Kind::Text) {
                    Some(strings::PM_JOIN_TEXT_ONLY)
                } else {
                    None
                };
                match note {
                    Some(n) => self.show_toast(hwnd, n, ERROR_TOAST_MS),
                    None => view = self.pm.join(to).or(view),
                }
            }
        }
        if let Some(v) = view {
            self.present(v);
        }
        deferred
    }

    /// S, E or T closed paste mode while Ctrl is still down.
    pub(super) fn closed_by_key(&mut self, hwnd: HWND) {
        hook::set_idle();
        self.end_pm(hwnd);
    }

    /// Closes paste mode without acting (Ctrl release missed, session locked).
    pub(super) fn abort_pm(&mut self, hwnd: HWND, why: &str) {
        hook::set_idle();
        if self.pm.abort() {
            dlog!("paste mode: cancelled ({why})");
            self.end_pm(hwnd);
            self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
        }
    }

    pub(super) fn end_pm(&mut self, hwnd: HWND) {
        self.pm_view = None;
        self.pm_shown = false;
        if self.search.take().is_some() {
            hook::set_idle();
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_PM_POLL);
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_DELAY);
            let _ = KillTimer(Some(hwnd), TIMER_SEARCH_SHOW);
            // Worker events were held back while paste mode was open.
            let _ = PostMessageW(Some(hwnd), WM_APP_WORKER, WPARAM(0), LPARAM(0));
        }
        if let Some(p) = &self.preview {
            p.hide();
        }
    }

    /// Where the preview goes, per `preview_anchor`.
    pub(super) fn preview_anchor(&self) -> Anchor {
        let s = &self.settings;
        match s.preview_anchor {
            settings::Anchor::Mouse => Anchor::Mouse(cursor_pos()),
            settings::Anchor::Caret => caret::rect().map_or_else(|| Anchor::Mouse(cursor_pos()), Anchor::Caret),
            settings::Anchor::Fixed => Anchor::Fixed(POINT { x: s.preview_x, y: s.preview_y }),
        }
    }

    /// Q, or Move to the clip's own channel: the clip goes to the front of
    /// `channel`; fixed clips keep their places.
    pub(super) fn move_to_front_local(&mut self, channel: u32, id: i64) {
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if let Some(i) = c.clips.iter().position(|m| m.id == id) {
            let clips = std::mem::take(&mut c.clips);
            c.clips = model::move_to_front(clips, i, |m| m.fixed);
        }
    }

    /// Shows a view, or keeps it for when the preview delay is over.
    pub(super) fn present(&mut self, v: View) {
        self.pm_view = Some(v);
        if self.pm_shown {
            self.show_preview(v);
        }
    }

    pub(super) fn show_preview(&mut self, v: View) {
        let anchor = self.pm_anchor;
        if v.help {
            let items = [
                Item::Text(Block { text: strings::PM_HELP_TITLE, color: popup::ACCENT, bold: true }),
                Item::Text(Block::plain(strings::PM_HELP)),
            ];
            if let Some(p) = self.preview.as_mut() {
                p.show(&items, anchor);
            }
            return;
        }
        let n = self.clips().len();
        let channel_name = self.ch().name.clone();
        let format_name = v.format.map(Format::name);
        let lines = self.settings.preview_lines as usize;
        let mut image = None;
        let mut details = None;
        let mut note = None;
        let mut footer = None;
        let (header, body) = match v.entry {
            None => {
                let mut body = strings::PM_EMPTY.to_string();
                if self.count() > 1 {
                    body = format!("{body}\n{}", strings::PM_EMPTY_CHANNELS);
                }
                (strings::pm_header(&channel_name, 0, 0), body)
            }
            Some(Entry::Live) => {
                let what = match clipboard::offered() {
                    Offered::Nothing => None,
                    Offered::Text => Some(strings::PM_LIVE_TEXT),
                    Offered::Image => Some(strings::PM_LIVE_IMAGE),
                    Offered::Files => Some(strings::PM_LIVE_FILES),
                    Offered::Other => Some(strings::PM_LIVE_OTHER),
                };
                let body = what.map_or_else(|| strings::PM_LIVE_EMPTY.to_string(), strings::pm_live_body);
                details = strings::pm_details(false, "", format_name, None);
                if v.format.is_some() {
                    note = Some(strings::PM_FORMAT_LIVE);
                }
                (strings::pm_header_live(&channel_name), body)
            }
            Some(Entry::Clip(i)) if v.join.is_some() => {
                let to = v.join.unwrap_or(i).min(n.saturating_sub(1));
                let parts: Vec<&str> = self.clips()[i..=to].iter().rev().map(|c| c.preview.as_str()).collect();
                let more = self.clips()[i..=to].iter().any(|c| c.preview.chars().count() >= capture::PREVIEW_CHARS);
                let joined = model::join_texts(&parts);
                let shown = match v.format {
                    Some(f) if f.previewable() => f.apply(&joined, "", ""),
                    _ => joined,
                };
                details = strings::pm_details(false, "", format_name, None);
                note = Some(match v.format {
                    Some(Format::Common) if v.multi => strings::PM_FORMAT_MULTI,
                    Some(Format::Common) => strings::PM_FORMAT_CHOOSE,
                    _ => strings::PM_JOINED,
                });
                (strings::pm_header_joined(&channel_name, i + 1, to + 1, n), strings::preview_body(&shown, more, lines))
            }
            Some(Entry::Clip(i)) => {
                let (id, kind, preview, fixed, tags, expires) = match self.clips().get(i) {
                    Some(c) => (c.id, c.kind, c.preview.clone(), c.fixed, c.tags.clone(), c.expires_utc),
                    None => (0, Kind::Text, String::new(), false, String::new(), None),
                };
                if self.settings.preview_footer
                    && let Some(c) = self.clips().get(i)
                {
                    let age = worker::now_utc_ms() - c.created_utc;
                    footer = Some(strings::pm_footer(c.source_exe.as_deref(), age));
                }
                // A copy from a sensitive program: when it goes (a fixed one stays).
                let left = expires.filter(|_| !fixed).map(|t| ((t - worker::now_utc_ms()).max(0) + 59_999) / 60_000);
                details = strings::pm_details(fixed, &tags, format_name, left);
                note = match v.format {
                    None => None,
                    Some(_) if kind != Kind::Text => Some(strings::PM_FORMAT_TEXT_ONLY),
                    Some(Format::Common) if v.multi => Some(strings::PM_FORMAT_MULTI),
                    Some(Format::Common) => Some(strings::PM_FORMAT_CHOOSE),
                    Some(_) => None,
                };
                let body = match kind {
                    // The size line goes under the picture.
                    Kind::Image => {
                        image = Some(id);
                        preview
                    }
                    _ => {
                        let more = preview.chars().count() >= capture::PREVIEW_CHARS;
                        let shown = match v.format {
                            Some(f) if kind == Kind::Text && f.previewable() => f.apply(&preview, "", ""),
                            _ => preview,
                        };
                        strings::preview_body(&shown, more, lines)
                    }
                };
                (strings::pm_header(&channel_name, i + 1, n), body)
            }
        };
        if let Some(id) = image {
            self.load_thumb(id);
        }
        let picture = match (image, &self.thumb) {
            (Some(id), Some((tid, Some(px)))) if *tid == id => Some(Item::Image(px)),
            _ => None,
        };
        let dim = |text| Item::Text(Block { text, color: popup::DIM, bold: false });
        let mut items = Vec::with_capacity(8);
        let titled;
        let hint;
        match v.action {
            Action::Paste => {
                items.push(Item::Text(Block { text: &header, color: popup::ACCENT, bold: true }));
                if let Some(d) = &details {
                    items.push(dim(d));
                }
                items.extend(picture);
                let color = if image.is_some() { popup::DIM } else { popup::FG };
                items.push(Item::Text(Block { text: &body, color, bold: false }));
                items.extend(note.map(dim));
                if v.backwards {
                    items.push(dim(strings::PM_BACKWARDS));
                }
                if v.multi {
                    items.push(dim(strings::PM_MULTI));
                }
                items.extend(footer.as_deref().map(dim));
            }
            action => {
                let all_hint;
                let (title, color, what, next) = match action {
                    Action::Cancel => (
                        strings::PM_CANCEL_TITLE,
                        popup::ACCENT_CANCEL,
                        strings::PM_CANCEL_HINT,
                        v.on_clip.then_some(strings::PM_CANCEL_NEXT),
                    ),
                    Action::Delete => (
                        strings::PM_DELETE_TITLE,
                        popup::ACCENT_DELETE,
                        strings::PM_DELETE_HINT,
                        Some(strings::PM_DELETE_NEXT),
                    ),
                    Action::Move => {
                        (strings::PM_MOVE_TITLE, popup::ACCENT, strings::PM_MOVE_HINT, Some(strings::PM_MOVE_NEXT))
                    }
                    Action::Copy => {
                        (strings::PM_COPY_TITLE, popup::ACCENT, strings::PM_COPY_HINT, Some(strings::PM_COPY_NEXT))
                    }
                    _ => {
                        all_hint = strings::pm_delete_all_hint(&channel_name, n);
                        (
                            strings::PM_DELETE_ALL_TITLE,
                            popup::ACCENT_DELETE,
                            all_hint.as_str(),
                            Some(strings::PM_DELETE_ALL_NEXT),
                        )
                    }
                };
                titled = format!("{title} \u{00B7} {header}");
                hint = match next {
                    Some(next) => format!("{what}\n{next}"),
                    None => what.to_string(),
                };
                items.push(Item::Text(Block { text: &titled, color, bold: true }));
                items.push(Item::Text(Block::plain(&hint)));
                if v.entry.is_some() {
                    items.extend(picture);
                    items.push(dim(&body));
                }
            }
        }
        if let Some(p) = self.preview.as_mut() {
            p.show(&items, anchor);
        }
    }

    /// Puts clip `id` on the clipboard in `format` and pastes it.
    pub(super) fn paste_clip(&mut self, hwnd: HWND, id: i64, format: Option<Format>, ctrl_down: bool) {
        match self.put_on_clipboard(hwnd, id, format) {
            Ok(()) => self.send_paste(hwnd, ctrl_down),
            Err(e) => {
                dlog!("paste: {e}");
                self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }

    /// Quick paste: clip `n` (1 = newest) of `quick_paste_channel`, pasted
    /// at once into the window in front. Ignored while paste mode, a search
    /// or a prompt is open.
    pub(super) fn quick_paste(&mut self, hwnd: HWND, n: u32) {
        if self.pm.is_active() || self.search.is_some() || self.prompt.is_some() || self.locked {
            return;
        }
        let channel = self.settings.quick_paste_channel.unwrap_or(self.active);
        let Some(c) = self.channels.get(channel as usize) else {
            dlog!("quick paste: no channel {channel}");
            self.show_toast(hwnd, &strings::quick_paste_no_channel_toast(channel), ERROR_TOAST_MS);
            return;
        };
        let Some(clip) = c.clips.get(n as usize - 1) else {
            dlog!("quick paste: channel {channel} has no clip {n}");
            let text = strings::quick_paste_missing_toast(&c.name, n);
            self.show_toast(hwnd, &text, ERROR_TOAST_MS);
            return;
        };
        let (id, kind) = (clip.id, clip.kind);
        dlog!("quick paste: clip {n} of channel {channel}");
        let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
        self.paste_clip(hwnd, id, quick_format(self.settings.default_format, kind), ctrl_down);
    }

    /// Makes `self.thumb` hold clip `id`'s thumbnail, loading it if needed.
    pub(super) fn load_thumb(&mut self, id: i64) {
        if matches!(self.thumb, Some((tid, _)) if tid == id) {
            return;
        }
        let px = self.reader().and_then(|r| {
            let png = r.thumb(id).map_err(|e| e.to_string())?.ok_or("no picture stored")?;
            imaging::decode(&png)
        });
        self.thumb = Some((id, px.inspect_err(|e| dlog!("preview of clip {id}: {e}")).ok()));
    }

    /// The read-only connection, opened when first needed.
    pub(super) fn reader(&mut self) -> Result<&Store, String> {
        if self.reader.is_none() {
            let r = Store::open_read_only(&self.paths.db_file()).map_err(|e| format!("cannot read the clips: {e}"))?;
            self.reader = Some(r);
        }
        Ok(self.reader.as_ref().expect("just opened"))
    }

    pub(super) fn commit(&mut self, hwnd: HWND, outcome: Outcome) -> Option<Deferred> {
        match outcome {
            Outcome::Nothing | Outcome::Closed => {}
            Outcome::Cancelled => self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS),
            Outcome::Delete { index } => {
                self.delete_at(index);
                self.show_toast(hwnd, strings::TOAST_DELETED, TOAST_MS);
            }
            Outcome::Move { index } | Outcome::Copy { index } => {
                if self.modal {
                    self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS);
                    return None;
                }
                let id = self.clips().get(index)?.id;
                return Some(Deferred::Channel {
                    id,
                    header: strings::pm_header(&self.ch().name, index + 1, self.clips().len()),
                    copy: matches!(outcome, Outcome::Copy { .. }),
                    target: unsafe { GetForegroundWindow() },
                });
            }
            Outcome::DeleteAll => {
                if !self.clips().is_empty() {
                    self.open_prompt(Prompt::DeleteAll { channel: self.active }, false);
                }
            }
            // Common Formats on a text clip: choose the format now, unless
            // one of our dialogs is already open (then paste it as it is).
            Outcome::Paste { index, pop, format: Some(Format::Common) }
                if !self.modal && self.clips().get(index).is_some_and(|c| c.kind == Kind::Text) =>
            {
                let id = self.clips()[index].id;
                match self.clip_payload(id) {
                    Ok(p) => {
                        let target = unsafe { GetForegroundWindow() };
                        return Some(Deferred::Choose { id: Some(id), text: p.text.unwrap_or_default(), pop, target });
                    }
                    Err(e) => {
                        dlog!("paste: {e}");
                        self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    }
                }
            }
            // Common Formats on a join: the joined text is kept now, and the
            // window chooses the format of what is pasted.
            Outcome::PasteJoined { from, to, format: Some(Format::Common) } if !self.modal => {
                let joined = self.joined_text(from, to).and_then(|t| self.put_text(hwnd, &t).map(|()| t));
                match joined.inspect(|t| self.keep_joined(t, self.synced_seq)) {
                    Ok(text) => {
                        let target = unsafe { GetForegroundWindow() };
                        return Some(Deferred::Choose { id: None, text, pop: false, target });
                    }
                    Err(e) => {
                        dlog!("paste: {e}");
                        self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    }
                }
            }
            o => self.paste_outcome(hwnd, o, false),
        }
        None
    }

    /// The full texts of clips `from` (newer) to `to` of the active channel,
    /// joined oldest first.
    pub(super) fn joined_text(&mut self, from: usize, to: usize) -> Result<String, String> {
        let ids: Vec<i64> =
            self.clips().get(from..=to).ok_or("the clips are gone")?.iter().rev().map(|c| c.id).collect();
        let mut parts = Vec::with_capacity(ids.len());
        for id in ids {
            parts.push(self.clip_payload(id)?.text.unwrap_or_default());
        }
        Ok(model::join_texts(&parts))
    }

    /// Keeps a joined text as a new clip of the active channel (not in the
    /// history: nothing was copied). `seq`: the clipboard sequence number at
    /// which the clipboard holds exactly that text, or 0.
    pub(super) fn keep_joined(&self, text: &str, seq: u32) {
        let clip = capture::text_clip(text, worker::now_utc_ms());
        dlog!("paste mode: joined text of {} characters kept in channel {}", text.chars().count(), self.active);
        self.worker.store(Box::new(clip), self.active, seq, false);
    }

    /// Pastes clips `from` to `to` joined, in `format`, and keeps the joined
    /// text as a new clip.
    pub(super) fn paste_joined(
        &mut self,
        hwnd: HWND,
        from: usize,
        to: usize,
        format: Option<Format>,
        ctrl_down: bool,
    ) -> Result<(), String> {
        let text = self.joined_text(from, to)?;
        match format.filter(|&f| f != Format::Common) {
            None => {
                self.put_text(hwnd, &text)?;
                self.keep_joined(&text, self.synced_seq);
            }
            // The clip keeps the joined text; the clipboard gets it formatted.
            Some(f) => {
                self.put_text(hwnd, &f.apply(&text, "", ""))?;
                self.keep_joined(&text, 0);
            }
        }
        self.send_paste(hwnd, ctrl_down);
        Ok(())
    }

    /// Pastes for `Outcome::Paste` or `PasteLive`. `ctrl_down`: the user
    /// still holds Ctrl (multi-paste).
    pub(super) fn paste_outcome(&mut self, hwnd: HWND, outcome: Outcome, ctrl_down: bool) {
        match outcome {
            Outcome::PasteLive => self.send_paste(hwnd, ctrl_down),
            Outcome::PasteJoined { from, to, format } => {
                if let Err(e) = self.paste_joined(hwnd, from, to, format, ctrl_down) {
                    dlog!("paste: {e}");
                    self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                }
            }
            Outcome::Paste { index, pop, format } => {
                let Some(c) = self.clips().get(index) else { return };
                let id = c.id;
                // Formats change text only, and Common Formats isn't a format
                // of its own (it pastes as it is during multi-paste).
                let format = format.filter(|&f| c.kind == Kind::Text && f != Format::Common);
                if let Err(e) = self.put_on_clipboard(hwnd, id, format) {
                    dlog!("paste: {e}");
                    self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    return;
                }
                self.send_paste(hwnd, ctrl_down);
                if pop {
                    self.delete_at(index);
                }
            }
            _ => {}
        }
    }

    pub(super) fn send_paste(&mut self, hwnd: HWND, ctrl_down: bool) {
        if let Err(e) = paste::send_ctrl_v(ctrl_down) {
            dlog!("paste: {e}");
            self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
        }
    }

    pub(super) fn clip_payload(&mut self, id: i64) -> Result<crate::store::Payload, String> {
        self.reader()?
            .payload(id)
            .map_err(|e| format!("cannot read the clip: {e}"))?
            .ok_or_else(|| "the clip is no longer stored".to_string())
    }

    /// Makes clip `id`, in `format`, the clipboard's content, unless it
    /// already is. A formatted clip is plain text.
    pub(super) fn put_on_clipboard(&mut self, hwnd: HWND, id: i64, format: Option<Format>) -> Result<(), String> {
        if clipboard::sequence_number() == self.synced_seq
            && self.synced_clip == Some(id)
            && self.synced_format == format
        {
            return Ok(());
        }
        let payload = self.clip_payload(id)?;
        match format {
            None => clipboard::write_payload(Some(hwnd), &payload)?,
            Some(f) => {
                let text = f.apply(payload.text.as_deref().unwrap_or(""), "", "");
                clipboard::write(Some(hwnd), &[(capture::CF_UNICODETEXT, &clipboard::text_bytes(&text))])?;
            }
        }
        self.synced_seq = clipboard::own_seq();
        self.synced_clip = Some(id);
        self.synced_format = format;
        Ok(())
    }

    /// Puts plain text that isn't a clip on the clipboard, without recording it.
    pub(super) fn put_text(&mut self, hwnd: HWND, text: &str) -> Result<(), String> {
        clipboard::write(Some(hwnd), &[(capture::CF_UNICODETEXT, &clipboard::text_bytes(text))])?;
        self.synced_seq = clipboard::own_seq();
        self.synced_clip = None;
        self.synced_format = None;
        Ok(())
    }

    /// The Common Formats window closed: paste what it chose into `target`.
    /// `id`: the clip, or None for a held copy (on the clipboard already).
    pub(super) fn chosen(&mut self, hwnd: HWND, id: Option<i64>, pop: bool, choice: FormatChoice, target: HWND) {
        dlog!(
            "common formats: {}",
            match &choice {
                FormatChoice::Cancel => "cancelled",
                FormatChoice::Original => "pasting the clip as it is",
                FormatChoice::Text(_) => "pasting the formatted text",
            }
        );
        let written = match choice {
            FormatChoice::Cancel => {
                self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
                return;
            }
            FormatChoice::Original => {
                foreground::give_back(target);
                match id {
                    Some(id) => self.put_on_clipboard(hwnd, id, None),
                    None => Ok(()),
                }
            }
            FormatChoice::Text(t) => {
                foreground::give_back(target);
                self.put_text(hwnd, &t)
            }
        };
        match written {
            Ok(()) => {
                self.send_paste(hwnd, false);
                if pop && let Some(id) = id {
                    self.delete_id(id);
                }
            }
            Err(e) => {
                dlog!("paste: {e}");
                self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }

    /// S: clip `index` onto the clipboard, as it was copied.
    pub(super) fn clip_to_clipboard(&mut self, hwnd: HWND, index: usize) {
        let Some(id) = self.clips().get(index).map(|c| c.id) else { return };
        match self.put_on_clipboard(hwnd, id, None) {
            Ok(()) => {
                let text = strings::on_clipboard_toast(&self.ch().name, index + 1);
                self.show_toast(hwnd, &text, TOAST_MS * 2);
            }
            Err(e) => {
                dlog!("to the clipboard: {e}");
                self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
            }
        }
    }
}

/// Quick paste's format: `default_format` on a text clip, unless it is Common
/// Formats, which would put a window in the way.
pub(super) fn quick_format(default: Option<Format>, kind: Kind) -> Option<Format> {
    default.filter(|&f| f != Format::Common && kind == Kind::Text)
}
