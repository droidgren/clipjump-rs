//! Clip data types shared by the store, the capture code and the UI (pure).

/// 128-bit content hash, used to skip a clip identical to the newest one.
pub type Hash = [u8; 16];

/// Channel 0, "Default". The only channel until v0.3.
pub const DEFAULT_CHANNEL: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Text = 0,
    Image = 1,
    Files = 2,
    Other = 3,
}

impl Kind {
    pub fn from_i64(v: i64) -> Kind {
        match v {
            0 => Kind::Text,
            1 => Kind::Image,
            2 => Kind::Files,
            _ => Kind::Other,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Text => "text",
            Kind::Image => "image",
            Kind::Files => "files",
            Kind::Other => "other",
        }
    }
}

/// What the UI keeps in memory for each clip: everything except the payload.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClipMeta {
    pub id: i64,
    pub channel: u32,
    /// Milliseconds since the Unix epoch, UTC.
    pub created_utc: i64,
    pub kind: Kind,
    /// Bytes of clipboard data the clip was made from.
    pub size: u64,
    /// What the preview shows: the first `PREVIEW_CHARS` characters of the
    /// text, the file names (`strings::files_preview`), or the image size.
    pub preview: String,
    pub fixed: bool,
    pub tags: String,
    pub hash: Hash,
    /// File name of the process that owned the clipboard, if known.
    pub source_exe: Option<String>,
}

/// A clip read from the clipboard, ready to be stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewClip {
    pub created_utc: i64,
    pub kind: Kind,
    pub size: u64,
    pub preview: String,
    /// The full text (CF_UNICODETEXT). It is stored once, in `clip.text`, and
    /// not repeated as a format.
    pub text: Option<String>,
    /// Other clipboard formats, by name: a registered name, or `CF_<id>` for
    /// a standard format.
    pub formats: Vec<(String, Vec<u8>)>,
    /// A smaller PNG of a large image, for the preview.
    pub thumb: Option<Vec<u8>>,
    pub hash: Hash,
    pub source_exe: Option<String>,
}
