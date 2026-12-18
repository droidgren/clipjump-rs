/* Clipjump Rust website: the paste-mode demo, the key map, the settings
   filter. No dependencies, no network, and it never reads or writes the
   real clipboard. Texts in the demo are the app's own (src/strings.rs). */
(function () {
  "use strict";

  var $ = function (s, r) { return (r || document).querySelector(s); };
  var $$ = function (s, r) { return Array.prototype.slice.call((r || document).querySelectorAll(s)); };
  var reducedMotion = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;

  function isEditable(el) {
    if (!el) return false;
    var t = el.tagName;
    return t === "INPUT" || t === "TEXTAREA" || t === "SELECT" || el.isContentEditable;
  }

  function inView(el, margin) {
    var r = el.getBoundingClientRect();
    var m = margin || 0;
    return r.bottom > m && r.top < window.innerHeight - m;
  }

  /* =================== The paste-mode demo =================== */

  var demo = $("#demo");
  var docEl = $("#doc");
  var previewEl = $("#preview");
  var toastEl = $("#toast");
  var statusEl = $("#status");
  var CHANNEL = "Default";

  var START_CLIPS = [
    { kind: "text", text: "Kim Larsen\n12 Harbour Road\nBristol BS1 4XE", src: "outlook.exe", ago: "just now" },
    { kind: "text", text: "PLEASE TRY IT BEFORE THURSDAY AND REPORT ANYTHING ODD IN THE TRACKER.", rich: true, src: "msedge.exe", ago: "2 minutes ago" },
    { kind: "text", text: "https://github.com/droidgren/clipjump-rs/releases", src: "msedge.exe", ago: "5 minutes ago" },
    { kind: "text", text: "The new build is ready for testing. It fixes the crash on startup and makes search about twice as fast.", src: "notepad.exe", ago: "20 minutes ago" },
    { kind: "image", w: 1280, h: 720, src: "SnippingTool.exe", ago: "1 hour ago" },
    { kind: "files", files: ["report.xlsx", "budget.xlsx", "logo.png"], src: "explorer.exe", ago: "yesterday" },
    { kind: "text", text: "git log --oneline -5", src: "WindowsTerminal.exe", ago: "2 days ago" }
  ];
  var START_DOC = "Hi team,\n\nA quick update before the weekend.\n\n";

  // Z steps through the app's default cycle_formats, after "none".
  var FORMATS = [null, "Common Formats", "Trim formatting", "Sentence case"];
  var ACTIONS = [
    { title: "Cancel", hint: "Release Ctrl to close without pasting.", next: "Press X again to delete this clip instead." },
    { title: "Delete", hint: "Release Ctrl to delete this clip.", next: "Press X again to move it to another channel instead." },
    { title: "Move", hint: "Release Ctrl to choose the channel to move this clip to.", next: "Press X again to copy it instead." },
    { title: "Copy", hint: "Release Ctrl to choose the channel to copy this clip to.", next: "Press X again to delete all clips in this channel instead." },
    { title: "Delete all", hint: null, next: "Press X again to cancel instead." }
  ];
  var IN_APP = {
    f: "F opens a search box over every channel. The demo has no search, but the Recipes show it.",
    h: "H opens the clip in Notepad (an image in Paint); saving changes the clip.",
    " ": "Space fixes the clip at its place: new copies go around it.",
    q: "Q moves the clip to the top.",
    t: "T asks for tags for the clip.",
    s: "S puts the clip on the clipboard without pasting.",
    e: "E exports the clip to a file in Documents.",
    arrowup: "Up and Down switch channels. The demo has only {Default}.",
    arrowdown: "Up and Down switch channels. The demo has only {Default}.",
    f1: "F1 lists the paste-mode keys."
  };

  var clips, doc, st;

  function freshState() {
    return {
      open: false, idx: 0, lastPasted: 0, fmt: 0, action: -1,
      join: 0, multi: false, openedAt: 0, taps: 0,
      ctrlLatched: false, shiftLatched: false, ctrlPhysical: false, shiftPhysical: false
    };
  }

  function reset() {
    clips = START_CLIPS.map(function (c) { return Object.assign({}, c); });
    doc = [{ type: "text", text: START_DOC }];
    st = freshState();
    hidePreview();
    setCapState("ctrl", false);
    setCapState("shift", false);
    renderDoc(false);
    status("");
  }

  function sentenceCase(t) {
    var out = "", start = true;
    for (var i = 0; i < t.length; i++) {
      var c = t[i];
      if (".?!\n\r".indexOf(c) >= 0) { start = true; out += c; }
      else if (c.toLowerCase() !== c.toUpperCase()) {
        out += start ? c.toUpperCase() : c.toLowerCase();
        start = false;
      } else {
        if (/[0-9]/.test(c)) start = false;
        out += c;
      }
    }
    return out;
  }

  function formatted(clip) {
    var f = FORMATS[st.fmt];
    if (clip.kind !== "text") return clip;
    if (f === "Sentence case") return { kind: "text", text: sentenceCase(clip.text) };
    if (f === "Trim formatting") return { kind: "text", text: clip.text };
    return clip;
  }

  function el(tag, cls, text) {
    var e = document.createElement(tag);
    if (cls) e.className = cls;
    if (text != null) e.textContent = text;
    return e;
  }

  function clipBody(clip, shown) {
    // shown: the clip after the paste format.
    var t = el("div", "t");
    if (clip.kind === "image") {
      t.appendChild(el("span", "pic pic-art"));
    } else if (clip.kind === "files") {
      t.textContent = clip.files.join("\n");
    } else if (shown.rich) {
      var b = el("b", "red", shown.text);
      t.appendChild(b);
    } else {
      var s = shown.text;
      if (s.length > 250) s = s.slice(0, 250) + "\u2026";
      t.textContent = s;
    }
    return t;
  }

  function renderPreview() {
    previewEl.textContent = "";
    previewEl.classList.remove("is-action");
    var n = clips.length;
    if (n === 0) {
      previewEl.appendChild(el("div", "t", "No clips yet. Copy something first.\nRelease Ctrl to close."));
      previewEl.hidden = false;
      return;
    }
    var clip = clips[st.idx];

    if (st.action >= 0) {
      var a = ACTIONS[st.action];
      previewEl.classList.add("is-action");
      previewEl.appendChild(el("div", "h", a.title));
      var hint = a.hint || ("Release Ctrl to delete all " + n + " clips in {" + CHANNEL + "}. You are asked first.");
      previewEl.appendChild(el("div", "t", hint + "\n" + a.next));
      previewEl.hidden = false;
      return;
    }

    if (st.join > 0) {
      var from = st.idx + 1, to = st.idx + st.join + 1;
      previewEl.appendChild(el("div", "h", "{" + CHANNEL + "} Clips " + from + " to " + to + " of " + n + ", joined"));
      previewEl.appendChild(el("div", "t", joinedText()));
      previewEl.appendChild(el("div", "f", "Joined oldest first, one per line. Releasing Ctrl pastes them and keeps them as a new clip."));
      previewEl.hidden = false;
      return;
    }

    previewEl.appendChild(el("div", "h", "{" + CHANNEL + "} Clip " + (st.idx + 1) + " of " + n));
    var f = FORMATS[st.fmt];
    if (f) previewEl.appendChild(el("div", "d", "Format: " + f));
    previewEl.appendChild(clipBody(clip, formatted(clip)));
    var foot;
    if (st.multi) foot = "Pasted. Enter pastes again; releasing Ctrl closes paste mode.";
    else if (f && clip.kind !== "text") foot = "Paste formats change text only: this clip is pasted as it is.";
    else if (f === "Common Formats") foot = "Release Ctrl to choose the format.";
    else foot = "Copied in " + clip.src + ", " + clip.ago;
    previewEl.appendChild(el("div", "f", foot));
    previewEl.hidden = false;
  }

  function hidePreview() { previewEl.hidden = true; }

  var toastTimer;
  function toast(text) {
    clearTimeout(toastTimer);
    toastEl.textContent = text;
    toastEl.hidden = false;
    toastTimer = setTimeout(function () { toastEl.hidden = true; }, 1700);
  }

  function status(text) { statusEl.textContent = text; }

  function renderDoc(flashLast) {
    docEl.textContent = "";
    doc.forEach(function (seg, i) {
      var node;
      if (seg.type === "text") node = el("span", null, seg.text);
      else if (seg.type === "image") { node = el("span"); node.appendChild(el("span", "pic pic-art")); node.appendChild(document.createTextNode("\n")); }
      else { node = el("span"); node.appendChild(el("span", "chip", "Attached: " + seg.files.join(", "))); node.appendChild(document.createTextNode("\n")); }
      if (flashLast && i === doc.length - 1) node.className = (node.className ? node.className + " " : "") + "pasted";
      docEl.appendChild(node);
    });
    var caretLine = el("span");
    caretLine.appendChild(el("span", "caret"));
    docEl.appendChild(caretLine);
    docEl.scrollTop = docEl.scrollHeight;
  }

  function pasteClip(clip) {
    if (clip.kind === "image") doc.push({ type: "image" });
    else if (clip.kind === "files") doc.push({ type: "files", files: clip.files });
    else doc.push({ type: "text", text: clip.text + "\n" });
    // Keep the document short: drop the oldest pastes, never the greeting.
    while (doc.length > 6) doc.splice(1, 1);
    renderDoc(true);
  }

  function joinedText() {
    var parts = [];
    for (var i = st.idx + st.join; i >= st.idx; i--) parts.push(clips[i].text);
    return parts.join("\n");
  }

  function openPasteMode() {
    st.open = true;
    st.idx = Math.min(st.lastPasted, Math.max(clips.length - 1, 0));
    st.action = -1;
    st.join = 0;
    st.multi = false;
    st.openedAt = Date.now();
    st.taps = 1;
    renderPreview();
    status("Paste mode is open. V older, C newer, release Ctrl to paste.");
  }

  function move(to) {
    var n = clips.length;
    if (!n) return;
    st.idx = ((to % n) + n) % n;
    st.join = 0;
    st.multi = false;
    renderPreview();
  }

  // A key pressed while Ctrl is held. Returns true if the demo used it.
  function press(k) {
    if (k === "v" && !st.open) { openPasteMode(); return true; }
    if (!st.open) return false;
    var n = clips.length;
    st.taps++;
    switch (k) {
      case "v": move(st.idx + 1); return true;
      case "c": move(st.idx - 1); return true;
      case "a": move(0); return true;
      case "z":
        st.fmt = (st.fmt + 1) % FORMATS.length;
        st.join = 0;
        renderPreview();
        status(FORMATS[st.fmt] ? "Format: " + FORMATS[st.fmt] + ". Z again for the next one." : "Back to pasting as copied.");
        return true;
      case "x":
        st.join = 0;
        st.action = st.action < 0 ? 0 : (st.action + 1) % ACTIONS.length;
        renderPreview();
        return true;
      case "j":
        if (!n) return true;
        var next = st.idx + st.join + 1;
        if (clips[st.idx].kind !== "text") { status("Only text clips can be joined."); return true; }
        if (next >= n) { status("There is no older clip to join."); return true; }
        if (clips[next].kind !== "text") { status("Only text clips can be joined."); return true; }
        st.action = -1;
        st.join++;
        renderPreview();
        status("Joined. Release Ctrl to paste them as one.");
        return true;
      case "enter":
        if (!n || st.action >= 0) return true;
        pasteClip(formatted(clips[st.idx]));
        st.multi = true;
        st.lastPasted = st.idx;
        renderPreview();
        status("Pasted, and paste mode stays open. Pick the next one.");
        return true;
    }
    if (/^[1-9]$/.test(k)) { move(st.idx + Number(k)); return true; }
    if (IN_APP[k]) { status(IN_APP[k]); return true; }
    return false;
  }

  function release(shift) {
    if (!st.open) return;
    st.open = false;
    hidePreview();
    var n = clips.length;
    if (!n) { status(""); return; }
    var quick = st.taps === 1 && Date.now() - st.openedAt < 300;

    if (st.action >= 0) {
      var a = ACTIONS[st.action].title;
      st.action = -1;
      if (a === "Cancel") toast("Cancelled");
      else if (a === "Delete") {
        clips.splice(st.idx, 1);
        st.lastPasted = Math.min(st.idx, Math.max(clips.length - 1, 0));
        toast("Clip deleted");
      } else if (a === "Delete all") {
        toast("Delete all " + n + " clips in {" + CHANNEL + "}?");
        status("In the app you are asked first. The demo keeps its clips.");
        return;
      } else {
        status("In the app a list of channels opens here, to " + a.toLowerCase() + " the clip to.");
        return;
      }
      status("");
      return;
    }

    if (st.join > 0) {
      var text = joinedText();
      pasteClip({ kind: "text", text: text });
      clips.unshift({ kind: "text", text: text, src: "Clipjump Rust", ago: "just now" });
      st.join = 0;
      st.lastPasted = 0;
      status("Pasted the joined text, and kept it as a new clip 1.");
      return;
    }

    if (st.multi) { st.multi = false; status("Paste mode closed."); return; }

    if (FORMATS[st.fmt] === "Common Formats" && clips[st.idx].kind === "text") {
      status("In the app the Common Formats window opens here: pick any format, see the result and edit it before it is pasted.");
      return;
    }

    pasteClip(formatted(clips[st.idx]));
    st.lastPasted = st.idx;
    if (shift) {
      clips.splice(st.idx, 1);
      st.lastPasted = Math.min(st.idx, Math.max(clips.length - 1, 0));
      toast("Clip deleted");
      status("Shift was down: pasted, then deleted.");
    } else if (quick) {
      status("A quick Ctrl+V pastes as usual.");
    } else {
      status("Pasted clip " + (st.idx + 1) + ". Next time paste mode starts here, until you copy something new.");
    }
  }

  /* ---------- Keycaps in the demo ---------- */

  function capFor(k) { return $('.demo .cap[data-key="' + k + '"]'); }

  function setCapState(k, down) {
    var c = capFor(k);
    if (!c) return;
    c.classList.toggle("is-down", down);
    if (k === "ctrl" || k === "shift") c.setAttribute("aria-pressed", String(down));
  }

  function flashCap(k) {
    var c = capFor(k);
    if (!c) return;
    c.classList.add("is-down");
    setTimeout(function () { c.classList.remove("is-down"); }, 140);
  }

  function ctrlDown() { return st.ctrlLatched || st.ctrlPhysical; }

  $$(".demo .cap[data-key]").forEach(function (cap) {
    cap.addEventListener("click", function () {
      if (playing) return;
      var k = cap.getAttribute("data-key");
      if (k === "ctrl") {
        if (st.ctrlLatched) {
          st.ctrlLatched = false;
          setCapState("ctrl", false);
          release(st.shiftLatched);
          st.shiftLatched = false;
          setCapState("shift", false);
        } else {
          st.ctrlLatched = true;
          setCapState("ctrl", true);
          status("Ctrl is held. Click V to open paste mode, and Ctrl again to let go.");
        }
        return;
      }
      if (k === "shift") {
        st.shiftLatched = !st.shiftLatched;
        setCapState("shift", st.shiftLatched);
        status(st.shiftLatched ? "Shift is held: releasing Ctrl pastes the clip, then deletes it." : "");
        return;
      }
      flashCap(k);
      if (!ctrlDown()) {
        if (k === "v") { st.ctrlLatched = true; setCapState("ctrl", true); }
        else { status("Hold Ctrl first (click it), then tap V."); return; }
      }
      if (!press(k) && !st.open) status("Tap V first to open paste mode.");
    });
  });

  $("#reset").addEventListener("click", reset);

  /* ---------- Real keyboard ---------- */

  function keyName(e) {
    var k = (e.key || "").toLowerCase();
    if (k === "spacebar") k = " ";
    if (k === "control" || k === "meta") return "ctrl";
    return k;
  }

  window.addEventListener("keydown", function (e) {
    if (isEditable(document.activeElement) || playing) return;
    var k = keyName(e);

    // The key map in "Keys" lights up for keys pressed while it is in view.
    if (keyMapKeydown(e, k)) return;

    if (!inView(demo, 80)) return;
    if (k === "ctrl") { st.ctrlPhysical = true; setCapState("ctrl", true); return; }
    if (k === "shift") { st.shiftPhysical = true; if (st.open) setCapState("shift", true); return; }
    if (!(e.ctrlKey || e.metaKey) || e.altKey) return;
    if (k === "c" && !st.open) return; // a real copy
    if (e.repeat && k !== "v" && k !== "c") { e.preventDefault(); return; }
    if (press(k)) {
      e.preventDefault();
      flashCap(k);
    }
  });

  window.addEventListener("keyup", function (e) {
    var k = keyName(e);
    if (k === "ctrl" && st.ctrlPhysical) {
      st.ctrlPhysical = false;
      setCapState("ctrl", st.ctrlLatched);
      if (!st.ctrlLatched) release(st.shiftPhysical || e.shiftKey);
    }
    if (k === "shift" && st.shiftPhysical) {
      st.shiftPhysical = false;
      setCapState("shift", st.shiftLatched);
    }
  });

  window.addEventListener("blur", function () {
    if (st.ctrlPhysical) {
      st.ctrlPhysical = false;
      setCapState("ctrl", st.ctrlLatched);
      if (st.open && !st.ctrlLatched) { st.open = false; hidePreview(); status(""); }
    }
  });

  // Copying text on this page adds it to the demo, as the app records copies.
  document.addEventListener("copy", function () {
    var sel = String(window.getSelection ? window.getSelection() : "").trim();
    if (!sel || st.open) return;
    if (clips.length && clips[0].kind === "text" && clips[0].text === sel) return;
    clips.unshift({ kind: "text", text: sel.slice(0, 2000), src: "your browser", ago: "just now" });
    st.lastPasted = 0;
    if (inView(demo)) toast("Transferred to Clipjump Rust {" + CHANNEL + "}");
    status("You copied text from this page. It is now clip 1 in the demo.");
  });

  /* ---------- Recipe playback ---------- */

  var PLAYS = {
    back: ["down", "v", "v", "v", "up"],
    multi: ["down", "v", "enter", "v", "v", "enter", "up"],
    format: ["down", "v", "v", "z", "z", "z", "up"],
    join: ["down", "v", "v", "v", "j", "up"]
  };
  var playing = false;

  function play(name) {
    if (playing) return;
    var steps = PLAYS[name];
    if (!steps) return;
    playing = true;
    $$(".play").forEach(function (b) { b.disabled = true; });
    if (st.open) { st.open = false; hidePreview(); }
    st.lastPasted = 0;
    st.fmt = 0;
    st.action = -1;
    st.ctrlLatched = false;
    st.shiftLatched = false;
    setCapState("shift", false);
    demo.scrollIntoView({ behavior: reducedMotion ? "auto" : "smooth", block: "center" });
    var i = 0;
    var gap = reducedMotion ? 450 : 700;
    function step() {
      if (i >= steps.length) {
        playing = false;
        $$(".play").forEach(function (b) { b.disabled = false; });
        return;
      }
      var s = steps[i++];
      if (s === "down") { setCapState("ctrl", true); status("Ctrl down..."); }
      else if (s === "up") { setCapState("ctrl", false); release(false); }
      else { flashCap(s); press(s); }
      setTimeout(step, gap);
    }
    setTimeout(step, reducedMotion ? 100 : 750);
  }

  $$(".play").forEach(function (b) {
    b.addEventListener("click", function () { play(b.getAttribute("data-play")); });
  });

  reset();

  /* =================== The key map =================== */

  var MAPS = {
    paste: {
      note: "Paste mode: keep Ctrl held while you press these.",
      keys: {
        ctrl: ["Hold it the whole time", "Releasing Ctrl pastes the clip shown.", 1],
        v: ["Older clip", "Opens paste mode first. Wraps around after the oldest.", 1],
        c: ["Newer clip", "Wraps around after the newest.", 1],
        a: ["Newest clip", "Back to clip 1."],
        "1": ["Jump 1 to 9 clips", "Each digit jumps that many clips; minus flips the direction."],
        "-": ["Flip the number keys", "Digits then jump to newer clips."],
        x: ["What releasing Ctrl does", "Steps through Cancel, Delete, Move and Copy (to another channel) and Delete all, which asks first.", 1],
        z: ["Paste format", "Steps through Common Formats, Trim formatting and Sentence case (cycle_formats). The preview shows the result.", 1],
        " ": ["Fix the clip in place", "New copies go around it, and it is never deleted by limits."],
        q: ["Move the clip to the top", "It becomes clip 1."],
        t: ["Tag the clip", "Tags are searched with F and shown in the preview."],
        s: ["To the clipboard, no paste", "Puts the clip on the Windows clipboard and closes."],
        e: ["Export to a file", "Documents\\Clipjump Rust export N.txt, or .png for an image."],
        enter: ["Paste, stay open", "Paste several clips in a row; releasing Ctrl then closes.", 1],
        h: ["Edit the clip", "Opens it in Notepad, or Paint for an image. Each save updates the clip."],
        j: ["Join the next older clip", "J again adds the one after. Pasted oldest first, one per line."],
        f: ["Search every channel", "Type words; Up and Down go through matches, Enter pastes.", 1],
        f1: ["List the keys", "A short list of all of these, in the app."],
        arrowup: ["Next channel", "Paste mode moves to the next channel's clips."],
        arrowdown: ["Previous channel", "Paste mode moves to the previous channel's clips."],
        shift: ["Paste, then delete", "Hold Shift as you release Ctrl."]
      }
    },
    action: {
      note: "Action Mode: press Ctrl+Shift+A, then one of these keys.",
      keys: {
        "1": ["Switch channel 0 to 9", "The number after the last channel makes a new one.", 1],
        "0": ["Channel 0, Default", "Where copies go to start with.", 1],
        p: ["PitSwap", "Switch to the channel named pit, and back. Copies there never go into the history.", 1],
        t: ["One-time stop", "The next copy isn't recorded.", 1],
        d: ["Disable or enable", "While disabled, nothing is recorded and Ctrl+V is a plain paste."],
        i: ["Incognito", "Clips are still recorded, but nothing goes into the history."],
        r: ["Rename the channel", "The active one."],
        b: ["Hold clip", "Copy what is selected without recording it, and look at it. Insert keeps it after all, F2 opens Common Formats, Esc closes."],
        c: ["Copy file paths", "Of the files selected in File Explorer or on the desktop, one per line.", 1],
        x: ["Copy the folder path", "Of the folder open in File Explorer."],
        f: ["Copy a file's contents", "The one selected file: an image file as an image, any other as text."],
        e: ["Settings", "The Settings dialog."],
        h: ["History window", "Every copy of the last 30 days.", 1],
        o: ["Channel Organizer", "Channels and their clips, to sort and edit.", 1],
        l: ["Ignore list", "Programs whose copies are never recorded. Can pick a window you click."],
        f2: ["Paste-mode keys", "Lists the keys of paste mode."],
        escape: ["Close", "Closes Action Mode."],
        ctrl: ["Ctrl+Shift+A opens it", "In any program, even while Clipjump Rust is disabled. Change it with action_mode under [hotkeys]."],
        shift: ["Ctrl+Shift+A opens it", "In any program, even while Clipjump Rust is disabled."],
        a: ["Ctrl+Shift+A opens it", "In any program, even while Clipjump Rust is disabled."]
      }
    }
  };
  // The digit keys share one entry each map.
  ["2", "3", "4", "5", "6", "7", "8", "9"].forEach(function (d) {
    MAPS.paste.keys[d] = MAPS.paste.keys["1"];
    MAPS.action.keys[d] = MAPS.action.keys["1"];
  });

  // [id, label, width in key units]; null = a half-key gap.
  var ROWS = [
    [["escape", "Esc", 1], null, ["f1", "F1", 1], ["f2", "F2", 1]],
    [null, ["1", "1"], ["2", "2"], ["3", "3"], ["4", "4"], ["5", "5"], ["6", "6"], ["7", "7"], ["8", "8"], ["9", "9"], ["0", "0"], ["-", "-"]],
    [["tab", "Tab", 1.5], ["q", "Q"], ["w", "W"], ["e", "E"], ["r", "R"], ["t", "T"], ["y", "Y"], ["u", "U"], ["i", "I"], ["o", "O"], ["p", "P"]],
    [["caps", "Caps", 1.75], ["a", "A"], ["s", "S"], ["d", "D"], ["f", "F"], ["g", "G"], ["h", "H"], ["j", "J"], ["k", "K"], ["l", "L"], ["enter", "Enter", 1.6]],
    [["shift", "Shift", 2.25], ["z", "Z"], ["x", "X"], ["c", "C"], ["v", "V"], ["b", "B"], ["n", "N"], ["m", "M"], null, ["arrowup", "\u2191"]],
    [["ctrl", "Ctrl", 1.6], ["win", "Win", 1.25], ["alt", "Alt", 1.25], [" ", "Space", 4.2], null, null, ["arrowdown", "\u2193"]]
  ];

  var board = $("#board");
  var boardNote = $("#board-note");
  var lgKey = $("#lg-key"), lgWhat = $("#lg-what"), lgMore = $("#lg-more");
  var currentMap = "paste";
  var KEY_PX = 50, GAP = 7;

  function label(id) {
    var names = { " ": "Space", enter: "Enter", escape: "Esc", arrowup: "Up", arrowdown: "Down", ctrl: "Ctrl", shift: "Shift", f1: "F1", f2: "F2", "-": "Minus" };
    return names[id] || id.toUpperCase();
  }

  function showLegend(id) {
    var info = MAPS[currentMap].keys[id];
    lgKey.textContent = label(id);
    if (info) { lgWhat.textContent = info[0]; lgMore.textContent = info[1]; }
    else { lgWhat.textContent = "Not used here"; lgMore.textContent = currentMap === "paste" ? "In paste mode, this key does nothing." : "In Action Mode, this key does nothing."; }
  }

  function buildBoard() {
    board.textContent = "";
    var keys = MAPS[currentMap].keys;
    ROWS.forEach(function (row) {
      var r = el("div", "row");
      row.forEach(function (k) {
        if (!k) { r.appendChild(el("span", "sp")); return; }
        var id = k[0], w = k[2] || 1;
        var info = keys[id];
        var cap = el(info ? "button" : "span", "cap", k[1]);
        cap.style.width = (KEY_PX * w + GAP * (w - 1)) + "px";
        if (info) {
          cap.type = "button";
          cap.setAttribute("data-k", id);
          cap.setAttribute("aria-label", label(id) + ": " + info[0]);
          if (info[2]) cap.classList.add("cap--amber");
          else cap.classList.add("cap--teal");
          cap.addEventListener("mouseenter", function () { showLegend(id); });
          cap.addEventListener("focus", function () { showLegend(id); });
          cap.addEventListener("click", function () { showLegend(id); });
        } else {
          cap.classList.add("cap--dead");
          cap.setAttribute("aria-hidden", "true");
        }
        r.appendChild(cap);
      });
      board.appendChild(r);
    });
    boardNote.textContent = MAPS[currentMap].note;
    lgKey.textContent = "Pick a key";
    lgWhat.textContent = "Lit keys do something.";
    lgMore.textContent = "Amber keys are the ones you will use most.";
  }

  function buildLists() {
    var host = $("#key-lists");
    var seen = {};
    [["paste", "Paste mode (Ctrl held)"], ["action", "Action Mode (Ctrl+Shift+A, then)"]].forEach(function (m) {
      var t = el("table", "ktable");
      var cap = el("caption", null, m[1]);
      cap.style.cssText = "text-align:left;font-weight:600;padding:16px 0 4px;color:#fff";
      t.appendChild(cap);
      var tb = el("tbody");
      seen = {};
      Object.keys(MAPS[m[0]].keys).forEach(function (id) {
        var info = MAPS[m[0]].keys[id];
        if (seen[info[0]]) return;
        seen[info[0]] = true;
        var name = /^[0-9]$/.test(id) && info === MAPS[m[0]].keys["1"] ? (m[0] === "paste" ? "1\u20139" : "1\u20139") : label(id);
        var tr = el("tr");
        tr.appendChild(el("th", null, name));
        tr.appendChild(el("td", null, info[0] + ". " + info[1]));
        tb.appendChild(tr);
      });
      t.appendChild(tb);
      host.appendChild(t);
    });
  }

  $$('#keys [role="tab"]').forEach(function (tab) {
    tab.addEventListener("click", function () {
      currentMap = tab.getAttribute("data-map");
      $$('#keys [role="tab"]').forEach(function (t) { t.setAttribute("aria-selected", String(t === tab)); });
      board.setAttribute("aria-labelledby", tab.id);
      buildBoard();
    });
  });

  function keyMapKeydown(e, k) {
    if (!board || !inView(board, 60) || inView(demo, 80)) return false;
    var cap = $('#board [data-k="' + (k === "control" ? "ctrl" : k) + '"]');
    if (!cap) return false;
    showLegend(k);
    cap.classList.add("is-down");
    setTimeout(function () { cap.classList.remove("is-down"); }, 160);
    if (k === " " || k === "arrowup" || k === "arrowdown" || k === "f1") e.preventDefault();
    return true;
  }

  buildBoard();
  buildLists();

  /* =================== Settings: tabs and filter =================== */

  var rows = $$("#srows .srow");
  rows.forEach(function (r, i) { $(".ln", r).textContent = String(i + 1); });
  var sec = "all";
  var find = $("#sfind");
  var empty = $("#sempty");

  function applyFilter() {
    var words = find.value.toLowerCase().split(/\s+/).filter(Boolean);
    var shownBySec = {};
    rows.forEach(function (r) {
      if (r.classList.contains("head")) return;
      var s = r.getAttribute("data-sec");
      var text = r.textContent.toLowerCase();
      var ok = (sec === "all" || s === sec) && words.every(function (w) { return text.indexOf(w) >= 0; });
      r.hidden = !ok;
      if (ok) shownBySec[s] = true;
    });
    // A section heading shows when its section shows anything; [history] & more
    // has several headings, each shown with the rows under it.
    var lastHead = null, any = false;
    rows.forEach(function (r) {
      if (r.classList.contains("head")) {
        if (lastHead) lastHead.hidden = !any;
        lastHead = r; any = false;
      } else if (!r.hidden) any = true;
    });
    if (lastHead) lastHead.hidden = !any;
    empty.hidden = Object.keys(shownBySec).length > 0;
  }

  $$("#stabs button").forEach(function (b) {
    b.addEventListener("click", function () {
      sec = b.getAttribute("data-sec");
      $$("#stabs button").forEach(function (x) { x.setAttribute("aria-selected", String(x === b)); });
      applyFilter();
    });
  });
  find.addEventListener("input", applyFilter);

  /* =================== The nav: mark the section in view =================== */

  var links = $$(".nav a");
  if ("IntersectionObserver" in window) {
    var io = new IntersectionObserver(function (entries) {
      entries.forEach(function (en) {
        if (!en.isIntersecting) return;
        links.forEach(function (a) { a.setAttribute("aria-current", String(a.getAttribute("href") === "#" + en.target.id)); });
      });
    }, { rootMargin: "-45% 0px -50% 0px" });
    links.forEach(function (a) {
      var t = document.querySelector(a.getAttribute("href"));
      if (t) io.observe(t);
    });
  }
})();
