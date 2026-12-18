//! Channels (PLAN.md §1.4): switching, moving clips between them, deleting.

use super::*;

impl App {
    /// Names `channel` (its number if `name` is empty), without a toast.
    pub(super) fn set_channel_name(&mut self, channel: u32, name: &str) {
        let name = model::channel_name(channel, name);
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if c.name != name {
            c.name = name.clone();
            self.worker.rename_channel(channel, name);
        }
    }

    /// Deletes clip `id` (a pop after Common Formats), wherever it is now.
    pub(super) fn delete_id(&mut self, id: i64) {
        if let Some((ch, i)) = self.find(id) {
            if ch != self.active {
                self.pm.clip_removed(ch, i);
            }
            self.delete_in(ch, i);
        }
    }

    /// Deletes clip `index` of the active channel.
    pub(super) fn delete_at(&mut self, index: usize) {
        self.delete_in(self.active, index);
    }

    pub(super) fn delete_in(&mut self, channel: u32, index: usize) {
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if index >= c.clips.len() {
            return;
        }
        let meta = c.clips.remove(index);
        self.worker.delete(meta.id);
        self.forget(&[meta.id]);
        self.update_tip();
    }

    /// Clips that are gone: their id can be given to the next clip.
    pub(super) fn forget(&mut self, ids: &[i64]) {
        if matches!(self.thumb, Some((id, _)) if ids.contains(&id)) {
            self.thumb = None;
        }
        if self.synced_clip.is_some_and(|id| ids.contains(&id)) {
            // The clipboard keeps the text, but it's no longer a clip.
            self.synced_clip = None;
        }
        for &id in ids {
            self.edits.forget(edit::Target::Clip(id));
        }
    }

    /// Clips the worker deleted to stay within `max_clips`.
    pub(super) fn removed(&mut self, ids: &[i64]) {
        for c in &mut self.channels {
            c.clips.retain(|m| !ids.contains(&m.id));
        }
        self.forget(ids);
        self.update_tip();
    }

    /// Makes `channel` the active one, outside paste mode.
    pub(super) fn switch_to(&mut self, hwnd: HWND, channel: u32) {
        self.pit_return = None;
        self.active = channel;
        self.update_tip();
        dlog!("channel {channel} is active");
        let text = strings::channel_active_toast(channel, self.name(channel));
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }

    /// Adds a channel after the last, named by its number as in the original.
    pub(super) fn new_channel(&mut self) -> u32 {
        let id = self.count();
        let name = id.to_string();
        self.channels.push(Channel { name: name.clone(), clips: Vec::new(), limits: Default::default() });
        self.worker.add_channel(id, name);
        id
    }

    /// Action Mode 0-9: switch to channel `n`, or make it if it is the next.
    pub(super) fn action_channel(&mut self, hwnd: HWND, n: u32) {
        if n > self.count() {
            let text = strings::channel_missing_toast(n, self.count());
            self.show_toast(hwnd, &text, ERROR_TOAST_MS);
            return;
        }
        if n == self.count() {
            self.new_channel();
        }
        self.switch_to(hwnd, n);
    }

    /// The channel chooser closed on `to` (`None` = a new channel): move or
    /// copy clip `id` there.
    pub(super) fn move_or_copy(&mut self, hwnd: HWND, id: i64, to: Option<u32>, copy: bool) {
        let Some((from, index)) = self.find(id) else {
            self.show_toast(hwnd, &strings::paste_failed_toast("the clip is no longer stored"), ERROR_TOAST_MS);
            return;
        };
        let to = to.filter(|&t| t < self.count()).unwrap_or_else(|| self.new_channel());
        if copy {
            self.worker.copy_clip(id, to);
            self.pm.clip_inserted(to);
        } else if from == to {
            self.move_to_front_local(to, id);
            self.worker.move_to_front(to, id);
        } else {
            // Paste mode already moved its start position past it.
            self.channels[from as usize].clips.remove(index);
            self.worker.move_clip(id, to);
            self.pm.clip_inserted(to);
        }
        self.update_tip();
        let text = strings::moved_toast(self.name(to), copy);
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }

    /// The Rename window closed with `name` for `channel`.
    pub(super) fn rename(&mut self, hwnd: HWND, channel: u32, name: &str) {
        let name = model::channel_name(channel, name);
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        if c.name == name {
            return;
        }
        c.name = name.clone();
        self.worker.rename_channel(channel, name.clone());
        self.update_tip();
        self.show_toast(hwnd, &strings::renamed_toast(channel, &name), TOAST_MS * 2);
    }

    /// PitSwap: to the channel named "pit", or back to where it came from.
    pub(super) fn pitswap(&mut self, hwnd: HWND) {
        if let Some(back) = self.pit_return.take() {
            if back < self.count() {
                self.active = back;
                self.update_tip();
                let text = strings::pitswap_off_toast(self.name(back));
                self.show_toast(hwnd, &text, TOAST_MS * 2);
            }
            return;
        }
        let text = match model::find_pit(self.channels.iter().map(|c| c.name.as_str())) {
            None => strings::PITSWAP_NO_PIT.to_string(),
            Some(pit) if pit == self.active => strings::pitswap_here_toast(self.name(pit)),
            Some(pit) => {
                self.pit_return = Some(self.active);
                self.active = pit;
                self.update_tip();
                strings::pitswap_on_toast(self.name(pit))
            }
        };
        dlog!("pitswap: channel {} is active", self.active);
        self.show_toast(hwnd, &text, TOAST_MS * 3);
    }
}

/// Channel `c` after channels `a` and `b` swapped places.
pub(super) fn swapped(c: u32, a: u32, b: u32) -> u32 {
    if c == a {
        b
    } else if c == b {
        a
    } else {
        c
    }
}
