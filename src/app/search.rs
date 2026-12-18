//! Search-paste mode (PLAN.md §1.3).

use super::*;
use crate::search::{self, Candidate};

/// Search-paste mode, while its box is open.
pub(super) struct Search {
    pub(super) sbox: SearchBox,
    /// Every clip, in the order matches are offered.
    pub(super) cands: Vec<Candidate>,
    pub(super) terms: Vec<String>,
    /// Indices into `cands`, and the one shown.
    pub(super) matches: Vec<usize>,
    pub(super) pos: usize,
    /// The window that was in front, to paste into.
    pub(super) target: HWND,
    /// The clip paste mode showed (channel, index), shown while the box is
    /// empty.
    pub(super) start: Option<(u32, usize)>,
    /// Where paste mode's preview was, for Ctrl+F.
    pub(super) pm_anchor: Anchor,
}

impl Search {
    /// The clip shown (channel, index): the match, or with nothing typed yet,
    /// paste mode's clip.
    pub(super) fn current(&self) -> Option<(u32, usize)> {
        if self.terms.is_empty() {
            return self.start;
        }
        let c = &self.cands[*self.matches.get(self.pos)?];
        Some((c.channel, c.index))
    }
}

impl App {
    /// F in paste mode: opens the search box where the preview is, and the
    /// preview moves below it. Paste mode stays open.
    pub(super) fn start_search(&mut self, hwnd: HWND) {
        if self.search.is_some() {
            return;
        }
        let at = match self.preview.as_ref().and_then(|p| p.rect()) {
            Some(r) => POINT { x: r.left, y: r.top },
            None => match self.pm_anchor {
                Anchor::Mouse(p) => POINT { x: p.x + 16, y: p.y + 16 },
                Anchor::Fixed(p) => p,
                Anchor::Caret(r) => POINT { x: r.left, y: r.bottom + 4 },
            },
        };
        let sbox = match SearchBox::open(self.hinst, hwnd, WM_APP_SEARCH, at) {
            Ok(b) => b,
            Err(e) => {
                dlog!("search-paste mode: {e}");
                self.show_toast(hwnd, &e, ERROR_TOAST_MS);
                return;
            }
        };
        let start = self.pm_view.and_then(|v| match v.entry {
            Some(Entry::Clip(i)) => Some((v.channel, i)),
            _ => None,
        });
        let cands = self.candidates();
        dlog!("search-paste mode: open over {} clips", cands.len());
        // Every key goes to the box now; Ctrl going up doesn't paste.
        hook::set_search();
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_PM_POLL);
            let _ = KillTimer(Some(hwnd), TIMER_PREVIEW_DELAY);
        }
        self.pm_shown = true;
        let pm_anchor = std::mem::replace(&mut self.pm_anchor, Anchor::Fixed(sbox.below()));
        let target = unsafe { GetForegroundWindow() };
        sbox.show();
        self.search =
            Some(Search { sbox, cands, terms: Vec::new(), matches: Vec::new(), pos: 0, target, start, pm_anchor });
        self.show_search();
    }

    /// Every clip, active channel first, newest first in each channel, with
    /// its text and tags to search.
    pub(super) fn candidates(&mut self) -> Vec<Candidate> {
        let texts: std::collections::HashMap<i64, String> = self
            .reader()
            .and_then(|r| r.search_texts().map_err(|e| e.to_string()))
            .inspect_err(|e| dlog!("search-paste mode: {e}"))
            .map(|v| v.into_iter().collect())
            .unwrap_or_default();
        let mut out = Vec::new();
        for ch in search::channel_order(self.active, self.count()) {
            for (index, c) in self.channels[ch as usize].clips.iter().enumerate() {
                let hay = match texts.get(&c.id) {
                    Some(t) => search::haystack(t),
                    None => search::haystack(&format!("{}\n{}", c.preview, c.tags)),
                };
                out.push(Candidate { channel: ch, index, id: c.id, hay });
            }
        }
        out
    }

    /// The preview under the search box: the match, or why there is none.
    pub(super) fn show_search(&mut self) {
        let Some(s) = &self.search else { return };
        let searching = !s.terms.is_empty();
        let counter = searching.then(|| strings::search_match(s.pos + 1, s.matches.len()));
        let clip = s.current().and_then(|(ch, i)| {
            let c = self.channels.get(ch as usize)?;
            let m = c.clips.get(i)?;
            let footer = self
                .settings
                .preview_footer
                .then(|| strings::pm_footer(m.source_exe.as_deref(), crate::worker::now_utc_ms() - m.created_utc));
            Some((ch, i, c.clips.len(), m.id, m.kind, m.preview.clone(), m.fixed, m.tags.clone(), footer))
        });
        let anchor = self.pm_anchor;
        let format_name = self.pm.format().map(Format::name);
        let footer = clip.as_ref().and_then(|c| c.8.clone());
        let (title, color, details, body, image) = match clip.clone() {
            None if searching => (
                strings::SEARCH_NO_MATCH.to_string(),
                popup::ACCENT_CANCEL,
                None,
                strings::SEARCH_NO_MATCH_HINT.to_string(),
                None,
            ),
            None => (strings::SEARCH_CUE.to_string(), popup::ACCENT, None, strings::SEARCH_START.to_string(), None),
            Some((ch, i, n, id, kind, preview, fixed, tags, _)) => {
                let format = format_name.filter(|_| kind == Kind::Text);
                let details = match (counter, strings::pm_details(fixed, &tags, format, None)) {
                    (Some(c), Some(d)) => Some(format!("{c} \u{00B7} {d}")),
                    (c, d) => c.or(d),
                };
                let (body, image) = if kind == Kind::Image {
                    (preview, Some(id))
                } else {
                    let more = preview.chars().count() >= capture::PREVIEW_CHARS;
                    (strings::preview_body(&preview, more, self.settings.preview_lines as usize), None)
                };
                (strings::pm_header(self.name(ch), i + 1, n), popup::ACCENT, details, body, image)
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
        let mut items = vec![Item::Text(Block { text: &title, color, bold: true })];
        if let Some(d) = &details {
            items.push(dim(d));
        }
        items.extend(picture);
        let body_color = if image.is_some() { popup::DIM } else { popup::FG };
        items.push(Item::Text(Block { text: &body, color: body_color, bold: false }));
        items.extend(footer.as_deref().map(dim));
        if clip.is_some() && !searching {
            items.push(dim(strings::SEARCH_START));
        }
        items.push(dim(strings::SEARCH_KEYS));
        if let Some(p) = self.preview.as_mut() {
            p.show(&items, anchor);
        }
    }

    /// A message from the search box.
    pub(super) fn on_search(&mut self, hwnd: HWND, code: usize) -> Option<Deferred> {
        let s = self.search.as_mut()?;
        match code {
            search_box::SB_CHANGED => {
                s.terms = search::terms(&s.sbox.text());
                s.matches = search::find(&s.cands, &s.terms);
                s.pos = 0;
                self.show_search();
            }
            search_box::SB_NEXT | search_box::SB_PREV if !s.matches.is_empty() => {
                let n = s.matches.len();
                s.pos = if code == search_box::SB_NEXT { (s.pos + 1) % n } else { (s.pos + n - 1) % n };
                self.show_search();
            }
            search_box::SB_ENTER => return self.search_paste(hwnd, false),
            search_box::SB_MULTI => return self.search_paste(hwnd, true),
            search_box::SB_BACK => self.search_back(hwnd),
            search_box::SB_ESCAPE => self.cancel_search(hwnd, true),
            search_box::SB_DEACTIVATED => self.cancel_search(hwnd, false),
            _ => {}
        }
        None
    }

    /// Enter: pastes the clip shown into the window that was in front and
    /// ends search-paste mode; `multi` (Ctrl+Enter): stays in it.
    pub(super) fn search_paste(&mut self, hwnd: HWND, multi: bool) -> Option<Deferred> {
        let s = self.search.as_ref()?;
        let (ch, i) = s.current()?;
        let target = s.target;
        let c = self.channels.get(ch as usize)?.clips.get(i)?;
        let (id, kind) = (c.id, c.kind);
        // Formats change text only.
        let format = self.pm.format().filter(|_| kind == Kind::Text);
        dlog!("search-paste mode: paste clip {} of channel {ch}{}", i + 1, if multi { ", stay" } else { "" });
        if multi {
            s.sbox.hide();
            foreground::give_back(target);
            let ctrl_down = unsafe { GetAsyncKeyState(VK_CONTROL.0 as i32) } < 0;
            self.paste_clip(hwnd, id, format.filter(|&f| f != Format::Common), ctrl_down);
            unsafe { SetTimer(Some(hwnd), TIMER_SEARCH_SHOW, SEARCH_SHOW_MS, None) };
            return None;
        }
        // The focus goes back while the box is still ours to give it from.
        s.sbox.hide();
        foreground::give_back(target);
        self.pm.abort();
        self.end_pm(hwnd);
        if format == Some(Format::Common) && !self.modal {
            match self.clip_payload(id) {
                Ok(p) => {
                    return Some(Deferred::Choose {
                        id: Some(id),
                        text: p.text.unwrap_or_default(),
                        pop: false,
                        target,
                    });
                }
                Err(e) => {
                    dlog!("paste: {e}");
                    self.show_toast(hwnd, &strings::paste_failed_toast(&e), ERROR_TOAST_MS);
                    return None;
                }
            }
        }
        self.paste_clip(hwnd, id, format.filter(|&f| f != Format::Common), false);
        None
    }

    /// Ctrl+F: back to paste mode, on the match shown.
    pub(super) fn search_back(&mut self, hwnd: HWND) {
        let Some(s) = self.search.take() else { return };
        let current = if s.terms.is_empty() { None } else { s.current() };
        let (target, anchor) = (s.target, s.pm_anchor);
        s.sbox.hide();
        foreground::give_back(target);
        drop(s);
        dlog!("search-paste mode: back to paste mode");
        self.pm_anchor = anchor;
        hook::set_active();
        let mut view = self.pm_view;
        if let Some((ch, i)) = current {
            if ch != self.active {
                self.pit_return = None;
                self.active = ch;
                self.update_tip();
                view = self.pm.switch(ch, self.clips().len()).or(view);
            }
            view = self.pm.select(i).or(view);
        }
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_SEARCH_SHOW);
            SetTimer(Some(hwnd), TIMER_PM_POLL, PM_POLL_MS, None);
        }
        if let Some(v) = view {
            self.present(v);
        }
    }

    /// Esc, or the box lost the focus: ends paste mode without pasting.
    /// `give_back`: the focus goes back to the window that had it.
    pub(super) fn cancel_search(&mut self, hwnd: HWND, give_back: bool) {
        let Some(s) = &self.search else { return };
        dlog!("search-paste mode: cancelled{}", if give_back { "" } else { " (another window took the focus)" });
        if give_back {
            s.sbox.hide();
            foreground::give_back(s.target);
        }
        self.pm.abort();
        self.end_pm(hwnd);
        self.show_toast(hwnd, strings::TOAST_CANCELLED, TOAST_MS);
    }
}
