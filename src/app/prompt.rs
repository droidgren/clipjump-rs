//! Prompts in the preview popup that wait for a key: Action Mode, Delete all,
//! a protected channel, Hold clip.

use super::*;

/// A prompt in the preview popup that waits for a key.
pub(super) enum Prompt {
    /// Action Mode; `keys`: F2 shows the paste-mode keys instead.
    Action { keys: bool },
    /// Delete all clips of `channel`?
    DeleteAll { channel: u32 },
    /// Record a copy in protected `channel`?
    Protected { clip: Box<NewClip>, channel: u32, seq: u32 },
    /// Hold clip: what was copied, shown and not recorded.
    Hold { clip: Box<NewClip>, seq: u32 },
}

impl Prompt {
    /// The keys it waits for (without Ctrl, Alt or Win).
    pub(super) fn keys(&self) -> Vec<u32> {
        match self {
            Prompt::Action { .. } => {
                let mut k: Vec<u32> = (0x30..=0x39).chain(VK_NUMPAD0..=VK_NUMPAD0 + 9).collect();
                k.extend(b"PTDIREHOCXFBL".iter().map(|&c| u32::from(c)));
                k.extend([VK_F2, VK_ESCAPE]);
                k
            }
            Prompt::DeleteAll { .. } => vec![VK_Y, VK_N, VK_ESCAPE],
            Prompt::Protected { .. } => vec![VK_Y, VK_N, VK_ESCAPE, VK_INSERT],
            Prompt::Hold { .. } => vec![VK_INSERT, VK_F2, VK_ESCAPE],
        }
    }
}

impl App {
    /// Shows `prompt` in the preview popup and lets the hook catch its keys.
    /// `here`: at the last paste mode's place (Delete all), else per
    /// `preview_anchor`.
    pub(super) fn open_prompt(&mut self, prompt: Prompt, here: bool) {
        if let Prompt::Protected { .. } = prompt {
            // As the original: a higher tone than the copy beep.
            let _ = std::thread::Builder::new().name("beep".into()).spawn(|| unsafe {
                let _ = Beep(2000, 200);
            });
        }
        if !here {
            self.pm_anchor = self.preview_anchor();
        }
        hook::set_prompt(&prompt.keys());
        self.prompt = Some(prompt);
        self.show_prompt();
    }

    pub(super) fn show_prompt(&mut self) {
        let Some(prompt) = &self.prompt else { return };
        let title;
        let body;
        let mut lines: Vec<(String, popup::Tone)> = Vec::new();
        match prompt {
            Prompt::Action { keys: false } => {
                title = strings::ACTION_TITLE.to_string();
                body = strings::action_menu(self.enabled, self.once != 0, self.incognito);
                let names = self.channels.iter().map(|c| c.name.as_str());
                lines.push((strings::action_channels(names, self.active), popup::DIM));
            }
            Prompt::Action { keys: true } => {
                title = strings::PM_HELP_TITLE.to_string();
                body = strings::PM_HELP.to_string();
                lines.push((strings::ACTION_PM_KEYS_BACK.to_string(), popup::DIM));
            }
            Prompt::DeleteAll { channel } => {
                let c = &self.channels[*channel as usize];
                title = strings::delete_all_prompt(&c.name, c.clips.len());
                body = strings::DELETE_ALL_DETAIL.to_string();
                lines.push((strings::DELETE_ALL_KEYS.to_string(), popup::DIM));
            }
            Prompt::Protected { channel, .. } => {
                title = strings::protected_prompt(self.name(*channel));
                body = strings::PROTECTED_DETAIL.to_string();
                lines.push((strings::protected_keys(self.name(DEFAULT_CHANNEL)), popup::DIM));
            }
            Prompt::Hold { clip, .. } => {
                title = strings::HOLD_TITLE.to_string();
                body = if clip.kind == Kind::Image {
                    clip.preview.clone()
                } else {
                    let more = clip.preview.chars().count() >= capture::PREVIEW_CHARS;
                    strings::preview_body(&clip.preview, more, self.settings.preview_lines as usize)
                };
                let keys = strings::hold_keys(&self.settings.trigger.to_string(), self.name(self.active));
                lines.push((keys, popup::DIM));
            }
        }
        let color = if matches!(prompt, Prompt::DeleteAll { .. }) { popup::ACCENT_DELETE } else { popup::ACCENT };
        let mut items = vec![Item::Text(Block { text: &title, color, bold: true }), Item::Text(Block::plain(&body))];
        items.extend(lines.iter().map(|(t, c)| Item::Text(Block { text: t, color: *c, bold: false })));
        let anchor = self.pm_anchor;
        if let Some(p) = self.preview.as_mut() {
            p.show(&items, anchor);
        }
    }

    /// Closes the prompt; worker events that waited are handled next.
    pub(super) fn close_prompt(&mut self, hwnd: HWND) -> Option<Prompt> {
        let prompt = self.prompt.take()?;
        hook::clear_prompt();
        if let Some(p) = &self.preview {
            p.hide();
        }
        unsafe {
            let _ = PostMessageW(Some(hwnd), WM_APP_WORKER, WPARAM(0), LPARAM(0));
        }
        Some(prompt)
    }

    /// A key of the open prompt.
    pub(super) fn answer_prompt(&mut self, hwnd: HWND, vk: u32) -> Option<Deferred> {
        if let Some(Prompt::Action { keys }) = &mut self.prompt
            && vk == VK_F2
        {
            *keys = !*keys;
            self.show_prompt();
            return None;
        }
        let prompt = self.close_prompt(hwnd)?;
        match prompt {
            Prompt::Action { .. } => {
                dlog!("action mode: key {vk:#04x}");
                match vk {
                    0x30..=0x39 => self.action_channel(hwnd, vk - 0x30),
                    _ if (VK_NUMPAD0..=VK_NUMPAD0 + 9).contains(&vk) => self.action_channel(hwnd, vk - VK_NUMPAD0),
                    0x50 => self.pitswap(hwnd),
                    0x54 => self.toggle_once(hwnd),
                    0x44 => self.set_enabled(hwnd, !self.enabled),
                    0x49 => self.toggle_incognito(hwnd),
                    0x52 if self.modal => self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS),
                    0x52 => {
                        return Some(Deferred::Rename {
                            channel: self.active,
                            target: unsafe { GetForegroundWindow() },
                        });
                    }
                    0x45 => return Some(Deferred::Command(Command::Settings)),
                    0x48 => return Some(Deferred::Command(Command::History)),
                    0x4F => return Some(Deferred::Command(Command::Organizer)),
                    0x42 => self.hold(hwnd),
                    0x43 => return Some(Deferred::Explorer(FromExplorer::Paths)),
                    0x58 => return Some(Deferred::Explorer(FromExplorer::Folder)),
                    0x46 => return Some(Deferred::Explorer(FromExplorer::FileData)),
                    0x4C if self.modal => self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS),
                    0x4C => return Some(Deferred::IgnoreList),
                    _ => {}
                }
            }
            Prompt::DeleteAll { channel } => {
                if vk == VK_Y {
                    self.delete_all(hwnd, channel);
                } else {
                    self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
                }
            }
            Prompt::Protected { clip, channel, seq } => match vk {
                VK_Y => self.worker.store(clip, channel, seq, self.history_on(channel)),
                VK_INSERT => self.worker.store(clip, DEFAULT_CHANNEL, seq, self.history_on(DEFAULT_CHANNEL)),
                _ => {
                    dlog!("capture seq {seq}: not recorded in protected channel {channel}");
                    self.show_toast(hwnd, strings::TOAST_NOT_RECORDED, TOAST_MS);
                }
            },
            Prompt::Hold { clip, seq } => match vk {
                VK_INSERT => {
                    dlog!("hold: capture seq {seq} recorded in channel {}", self.active);
                    self.worker.store(clip, self.active, seq, self.history_on(self.active));
                }
                VK_F2 if clip.kind != Kind::Text => self.show_toast(hwnd, strings::HOLD_NOT_TEXT, ERROR_TOAST_MS),
                VK_F2 if self.modal => self.show_toast(hwnd, strings::TOAST_BUSY, ERROR_TOAST_MS),
                VK_F2 => {
                    let text = clip.text.unwrap_or_default();
                    let target = unsafe { GetForegroundWindow() };
                    return Some(Deferred::Choose { id: None, text, pop: false, target });
                }
                _ => dlog!("hold: closed"),
            },
        }
        None
    }

    /// Action Mode, from its hotkey or the tray: opens it, or closes it if
    /// open. Not during paste mode or another prompt.
    pub(super) fn action_mode(&mut self, hwnd: HWND) {
        match self.prompt {
            Some(Prompt::Action { .. }) => {
                self.close_prompt(hwnd);
            }
            Some(_) => {}
            None if self.pm.is_active() => {}
            None => {
                dlog!("action mode");
                self.open_prompt(Prompt::Action { keys: false }, false);
            }
        }
    }

    /// Delete all, confirmed: every clip of `channel`, fixed ones too.
    pub(super) fn delete_all(&mut self, hwnd: HWND, channel: u32) {
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        let ids: Vec<i64> = c.clips.drain(..).map(|m| m.id).collect();
        self.worker.clear(channel);
        self.pm.channel_cleared(channel);
        self.forget(&ids);
        self.update_tip();
        let text = strings::all_deleted_toast(self.name(channel), ids.len());
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }
}

impl App {
    /// The command line's `--clear` (`fixed_too` false) and `--clear-all`:
    /// no question, it is for scripts.
    pub(super) fn clear_channel(&mut self, hwnd: HWND, channel: u32, fixed_too: bool) {
        if fixed_too {
            self.delete_all(hwnd, channel);
            return;
        }
        let Some(c) = self.channels.get_mut(channel as usize) else { return };
        let (fixed, gone): (Vec<ClipMeta>, Vec<ClipMeta>) =
            std::mem::take(&mut c.clips).into_iter().partition(|m| m.fixed);
        c.clips = fixed;
        let ids: Vec<i64> = gone.iter().map(|m| m.id).collect();
        self.worker.clear_unfixed(channel);
        self.pm.channel_cleared(channel);
        self.forget(&ids);
        self.update_tip();
        let text = strings::all_deleted_toast(self.name(channel), ids.len());
        self.show_toast(hwnd, &text, TOAST_MS * 2);
    }
}
