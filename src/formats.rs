//! Paste formats (PLAN.md §1.7, §3 v0.2): pure text transforms, applied to a
//! text clip as it is pasted. A formatted paste is plain text.
//!
//! Z in paste mode steps through some of them (the `cycle_formats` setting).
//! "Common Formats" is not a transform itself: it opens a window at paste time
//! to pick any of the others, Regex replace included, and to edit the result.
//!
//! The behavior follows the original's format plugins; the code is our own.

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Format {
    Common,
    TrimFormatting,
    TrimWhitespace,
    SentenceCase,
    Lowercase,
    Uppercase,
    NumberedList,
    HtmlList,
    BbcodeList,
    DeHtml,
    UnHtml,
    RegexReplace,
}

/// The name of "no format" in the settings file.
pub const NONE_ID: &str = "none";

impl Format {
    pub const ALL: [Format; 12] = [
        Format::Common,
        Format::TrimFormatting,
        Format::TrimWhitespace,
        Format::SentenceCase,
        Format::Lowercase,
        Format::Uppercase,
        Format::NumberedList,
        Format::HtmlList,
        Format::BbcodeList,
        Format::DeHtml,
        Format::UnHtml,
        Format::RegexReplace,
    ];

    /// The name in the settings file.
    pub fn id(self) -> &'static str {
        match self {
            Format::Common => "common",
            Format::TrimFormatting => "trim_formatting",
            Format::TrimWhitespace => "trim_whitespace",
            Format::SentenceCase => "sentence_case",
            Format::Lowercase => "lowercase",
            Format::Uppercase => "uppercase",
            Format::NumberedList => "numbered_list",
            Format::HtmlList => "html_list",
            Format::BbcodeList => "bbcode_list",
            Format::DeHtml => "dehtml",
            Format::UnHtml => "unhtml",
            Format::RegexReplace => "regex_replace",
        }
    }

    pub fn from_id(id: &str) -> Option<Format> {
        Format::ALL.into_iter().find(|f| f.id().eq_ignore_ascii_case(id.trim()))
    }

    /// The name people read, in the preview and the Common Formats window.
    pub fn name(self) -> &'static str {
        match self {
            Format::Common => "Common Formats",
            Format::TrimFormatting => "Trim formatting",
            Format::TrimWhitespace => "Trim white space",
            Format::SentenceCase => "Sentence case",
            Format::Lowercase => "lowercase",
            Format::Uppercase => "UPPERCASE",
            Format::NumberedList => "Numbered list",
            Format::HtmlList => "HTML list",
            Format::BbcodeList => "BBCode list",
            Format::DeHtml => "DeHTML",
            Format::UnHtml => "UnHTML",
            Format::RegexReplace => "Regex replace",
        }
    }

    /// One or two sentences for the Common Formats window.
    pub fn about(self) -> &'static str {
        match self {
            Format::Common => "Opens this window when you paste, to choose a format.",
            Format::TrimFormatting => {
                "Plain text without formatting, with spaces, tabs and line breaks removed from both ends."
            }
            Format::TrimWhitespace => "Removes spaces, tabs and line breaks from both ends of the text.",
            Format::SentenceCase => "Lowercase, with a capital letter at the start of each sentence and line.",
            Format::Lowercase => "All letters lowercase.",
            Format::Uppercase => "All letters uppercase.",
            Format::NumberedList => "Numbers the lines: \"1. \", \"2. \" and so on.",
            Format::HtmlList => "Puts <li> before each line.",
            Format::BbcodeList => "Puts [*] before each line.",
            Format::DeHtml => {
                "Makes text safe to put in HTML: & < > \" become &amp; &lt; &gt; &quot;, and each line break gets a <br>."
            }
            Format::UnHtml => {
                "Turns HTML into plain text: <br> becomes a line break, tags are removed, and entities such as &amp; are decoded."
            }
            Format::RegexReplace => {
                "Replaces every match of a regular expression. Start it with (?i) to ignore case; $1 in the replacement is the first group."
            }
        }
    }

    /// Can show its result in the paste-mode preview. Common Formats is
    /// chosen later, and Regex replace needs its search text.
    pub fn previewable(self) -> bool {
        !matches!(self, Format::Common | Format::RegexReplace)
    }

    /// Can be the default format or in the Z cycle: Regex replace needs the
    /// search text that only the Common Formats window asks for.
    pub fn cyclable(self) -> bool {
        self != Format::RegexReplace
    }

    /// The text pasted with this format. `search` and `replace` are for Regex
    /// replace; Common Formats leaves the text as it is.
    pub fn apply(self, text: &str, search: &str, replace: &str) -> String {
        match self {
            Format::Common => text.to_string(),
            Format::TrimFormatting => {
                text.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n' | '\u{A0}')).to_string()
            }
            Format::TrimWhitespace => trim_ws(text).to_string(),
            Format::SentenceCase => sentence_case(text),
            Format::Lowercase => text.to_lowercase(),
            Format::Uppercase => text.to_uppercase(),
            Format::NumberedList => {
                let mut out = String::new();
                for (i, line) in lines(trim_list(text)).enumerate() {
                    out.push_str(&format!("{}. {line}\r\n", i + 1));
                }
                out
            }
            Format::HtmlList => prefix_lines(trim_list(text), "<li>"),
            Format::BbcodeList => prefix_lines(trim_list(text), "[*]"),
            Format::DeHtml => trim_ws(&escape_html(text)).to_string(),
            Format::UnHtml => unhtml(text),
            Format::RegexReplace => regex_replace(text, search, replace),
        }
    }
}

fn trim_ws(text: &str) -> &str {
    text.trim_matches(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

/// The lists drop blank lines and spaces at both ends first.
fn trim_list(text: &str) -> &str {
    text.trim_matches(|c| matches!(c, ' ' | '\r' | '\n'))
}

/// Lines without their line breaks (CRLF or LF).
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split('\n').map(|l| l.strip_suffix('\r').unwrap_or(l))
}

/// `prefix` before every line; the line breaks stay as they were.
fn prefix_lines(text: &str, prefix: &str) -> String {
    let mut out = String::with_capacity(text.len() + 8);
    for piece in text.split_inclusive('\n') {
        out.push_str(prefix);
        out.push_str(piece);
    }
    if text.is_empty() {
        out.push_str(prefix);
    }
    out
}

/// Everything lowercase except the first letter of each sentence: at the
/// start, and after `.`, `?`, `!` or a line break. A sentence that starts with
/// a digit ("2nd place") gets no capital.
fn sentence_case(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut start = true;
    for c in text.chars() {
        if matches!(c, '.' | '?' | '!' | '\n' | '\r') {
            start = true;
            out.push(c);
        } else if c.is_alphabetic() {
            if start {
                out.extend(c.to_uppercase());
                start = false;
            } else {
                out.extend(c.to_lowercase());
            }
        } else {
            if c.is_numeric() {
                start = false;
            }
            out.push(c);
        }
    }
    out
}

fn escape_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 8);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\r' if chars.peek() == Some(&'\n') => {
                chars.next();
                out.push_str("<br>\r\n");
            }
            '\n' => out.push_str("<br>\n"),
            c => out.push(c),
        }
    }
    out
}

/// HTML to plain text: `<br>` becomes a line break, tags go, entities are
/// decoded (tags are removed first, so `&lt;b&gt;` stays as the text "<b>").
fn unhtml(html: &str) -> String {
    let mut text = String::with_capacity(html.len());
    let mut rest = html;
    while let Some(open) = rest.find('<') {
        text.push_str(&rest[..open]);
        let after = &rest[open..];
        match after.find('>') {
            // "<" followed directly by ">" or a space isn't a tag.
            Some(close) if close > 1 && !after[1..].starts_with(char::is_whitespace) => {
                let tag = &after[1..close];
                let name = tag.trim_end_matches('/').trim().to_ascii_lowercase();
                if name == "br" {
                    text.push_str("\r\n");
                }
                rest = &after[close + 1..];
            }
            _ => {
                text.push('<');
                rest = &after[1..];
            }
        }
    }
    text.push_str(rest);
    let decoded = decode_entities(&text);
    trim_ws(&decoded).to_string()
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        let end = after.find(';').filter(|&e| e > 0 && e <= 10);
        match end.and_then(|e| entity(&after[..e]).map(|c| (e, c))) {
            Some((e, c)) => {
                out.push(c);
                rest = &after[e + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The character an entity names (without `&` and `;`): numeric, or one of
/// the common names.
fn entity(name: &str) -> Option<char> {
    if let Some(num) = name.strip_prefix('#') {
        let code = match num.strip_prefix(['x', 'X']) {
            Some(hex) => u32::from_str_radix(hex, 16).ok()?,
            None => num.parse().ok()?,
        };
        return char::from_u32(code).filter(|&c| c != '\0');
    }
    const NAMED: &[(&str, char)] = &[
        ("amp", '&'),
        ("lt", '<'),
        ("gt", '>'),
        ("quot", '"'),
        ("apos", '\''),
        ("nbsp", '\u{A0}'),
        ("copy", '\u{A9}'),
        ("reg", '\u{AE}'),
        ("trade", '\u{2122}'),
        ("deg", '\u{B0}'),
        ("plusmn", '\u{B1}'),
        ("times", '\u{D7}'),
        ("divide", '\u{F7}'),
        ("middot", '\u{B7}'),
        ("para", '\u{B6}'),
        ("sect", '\u{A7}'),
        ("laquo", '\u{AB}'),
        ("raquo", '\u{BB}'),
        ("euro", '\u{20AC}'),
        ("pound", '\u{A3}'),
        ("yen", '\u{A5}'),
        ("cent", '\u{A2}'),
        ("hellip", '\u{2026}'),
        ("ndash", '\u{2013}'),
        ("mdash", '\u{2014}'),
        ("lsquo", '\u{2018}'),
        ("rsquo", '\u{2019}'),
        ("sbquo", '\u{201A}'),
        ("ldquo", '\u{201C}'),
        ("rdquo", '\u{201D}'),
        ("bdquo", '\u{201E}'),
        ("bull", '\u{2022}'),
        ("shy", '\u{AD}'),
        ("ensp", '\u{2002}'),
        ("emsp", '\u{2003}'),
        ("thinsp", '\u{2009}'),
    ];
    NAMED.iter().find(|(n, _)| *n == name).map(|&(_, c)| c)
}

/// Every match of `search` replaced. The text is unchanged when `search` is
/// empty or not a valid pattern.
fn regex_replace(text: &str, search: &str, replace: &str) -> String {
    if search.is_empty() {
        return text.to_string();
    }
    match regex_lite::Regex::new(search) {
        Ok(re) => re.replace_all(text, replace).into_owned(),
        Err(_) => text.to_string(),
    }
}

/// Checks a Regex replace pattern; the message says what is wrong.
pub fn check_regex(search: &str) -> Result<(), String> {
    if search.is_empty() {
        return Ok(());
    }
    regex_lite::Regex::new(search)
        .map(|_| ())
        .map_err(|e| e.to_string().lines().last().unwrap_or("").trim().to_string())
}

/// Lone LF line breaks as CRLF, as Windows edit controls need them.
pub fn crlf(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + text.len() / 16);
    let mut prev = '\0';
    for c in text.chars() {
        if c == '\n' && prev != '\r' {
            out.push('\r');
        }
        out.push(c);
        prev = c;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use Format::*;

    fn f(fmt: Format, text: &str) -> String {
        fmt.apply(text, "", "")
    }

    #[test]
    fn ids_round_trip() {
        for fmt in Format::ALL {
            assert_eq!(Format::from_id(fmt.id()), Some(fmt));
            assert!(!fmt.name().is_empty() && !fmt.about().is_empty());
        }
        assert_eq!(Format::from_id(" Sentence_Case "), Some(SentenceCase));
        assert_eq!(Format::from_id(NONE_ID), None);
        assert_eq!(Format::from_id("bold"), None);
    }

    #[test]
    fn trims() {
        assert_eq!(f(TrimFormatting, "\u{A0} \t hello world \r\n\r\n"), "hello world");
        assert_eq!(f(TrimWhitespace, "\r\n\t hello world \r\n"), "hello world");
        // Trim white space keeps a no-break space; trim formatting doesn't.
        assert_eq!(f(TrimWhitespace, "\u{A0}x"), "\u{A0}x");
        assert_eq!(f(TrimFormatting, ""), "");
        assert_eq!(f(Common, " as is \r\n"), " as is \r\n");
    }

    #[test]
    fn cases() {
        assert_eq!(f(Lowercase, "ÅÄÖ Straße"), "åäö straße");
        assert_eq!(f(Uppercase, "åäö straße"), "ÅÄÖ STRASSE");
        assert_eq!(f(SentenceCase, "HELLO WORLD. i AM here! yes? ok"), "Hello world. I am here! Yes? Ok");
        assert_eq!(f(SentenceCase, "first line\r\nsECOND LINE"), "First line\r\nSecond line");
        assert_eq!(f(SentenceCase, "  \"quoted START\". ÉCOLE"), "  \"Quoted start\". École");
        assert_eq!(f(SentenceCase, "2ND PLACE. done"), "2nd place. Done");
        assert_eq!(f(SentenceCase, ""), "");
    }

    #[test]
    fn lists() {
        assert_eq!(f(NumberedList, "\r\n apples\r\npears\r\n\r\n"), "1. apples\r\n2. pears\r\n");
        assert_eq!(f(NumberedList, "a\nb"), "1. a\r\n2. b\r\n");
        assert_eq!(f(HtmlList, "\r\none\r\ntwo\r\n"), "<li>one\r\n<li>two");
        assert_eq!(f(BbcodeList, "one\ntwo"), "[*]one\n[*]two");
        assert_eq!(f(HtmlList, ""), "<li>");
    }

    #[test]
    fn dehtml() {
        assert_eq!(f(DeHtml, "a < b & \"c\" > d\r\nnext\n"), "a &lt; b &amp; &quot;c&quot; &gt; d<br>\r\nnext<br>");
        assert_eq!(f(DeHtml, "  é  "), "é");
    }

    #[test]
    fn unhtml() {
        assert_eq!(
            f(UnHtml, "<p>Fish &amp; chips<br>for <b>two</b>&nbsp;&#8364;9 &#x263A;</p>\n"),
            "Fish & chips\r\nfor two\u{A0}\u{20AC}9 \u{263A}"
        );
        assert_eq!(f(UnHtml, "line<BR/>next<br />last"), "line\r\nnext\r\nlast");
        // Escaped markup stays as text; a lone < is kept.
        assert_eq!(f(UnHtml, "&lt;b&gt; is bold, 1 < 2"), "<b> is bold, 1 < 2");
        assert_eq!(f(UnHtml, "a <> b & c &unknown; &#0;"), "a <> b & c &unknown; &#0;");
    }

    #[test]
    fn regex_replace() {
        assert_eq!(RegexReplace.apply("a-b-c", "-", "_"), "a_b_c");
        assert_eq!(RegexReplace.apply("John Smith", r"(\w+) (\w+)", "$2, $1"), "Smith, John");
        assert_eq!(RegexReplace.apply("ABC abc", "(?i)b", "x"), "AxC axc");
        // An empty or invalid pattern leaves the text alone.
        assert_eq!(RegexReplace.apply("a-b", "", "_"), "a-b");
        assert_eq!(RegexReplace.apply("a-b", "(", "_"), "a-b");
        assert!(check_regex("(").is_err());
        assert_eq!(check_regex("a+"), Ok(()));
    }

    #[test]
    fn which_can_be_previewed_or_cycled() {
        assert!(!Common.previewable() && !RegexReplace.previewable() && SentenceCase.previewable());
        assert!(Common.cyclable() && !RegexReplace.cyclable());
    }

    #[test]
    fn crlf_line_breaks() {
        assert_eq!(crlf("a\nb\r\nc\n"), "a\r\nb\r\nc\r\n");
        assert_eq!(crlf(""), "");
    }
}
