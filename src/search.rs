//! Searching clips and history (pure).
//!
//! As in the original (`SuperInstr`): the search text is split into words at
//! spaces, and an item matches if every word is somewhere in it, in any
//! order and any case.
//!
//! Search-paste mode (PLAN.md §1.3) searches every channel. Its matches run
//! from the active channel on, wrapping, newest clip first in each channel.

/// The words of a search text, in lower case; empty = nothing to search for.
pub fn terms(query: &str) -> Vec<String> {
    query.split_whitespace().map(str::to_lowercase).collect()
}

/// True if `hay` (already in lower case) holds every term.
pub fn matches(hay: &str, terms: &[String]) -> bool {
    terms.iter().all(|t| hay.contains(t.as_str()))
}

/// Text made ready for `matches`.
pub fn haystack(text: &str) -> String {
    text.to_lowercase()
}

/// A clip that search-paste mode can find.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub channel: u32,
    /// Its index in the channel, 0 = newest.
    pub index: usize,
    pub id: i64,
    /// Its text, tags and preview, in lower case.
    pub hay: String,
}

/// The order search-paste mode goes through channels: `active` first, then
/// the ones after it, wrapping.
pub fn channel_order(active: u32, count: u32) -> impl Iterator<Item = u32> {
    (0..count).map(move |i| (active + i) % count.max(1))
}

/// The indices of the candidates that match, in candidate order.
pub fn find(cands: &[Candidate], terms: &[String]) -> Vec<usize> {
    if terms.is_empty() {
        return Vec::new();
    }
    cands.iter().enumerate().filter(|(_, c)| matches(&c.hay, terms)).map(|(i, _)| i).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words_in_any_order_and_case() {
        let t = terms("  Foo  BAR ");
        assert_eq!(t, ["foo", "bar"]);
        assert!(matches(&haystack("a bar and a FOO"), &t));
        assert!(!matches(&haystack("foo only"), &t));
        // Not only ASCII.
        assert!(matches(&haystack("ÅSA ÖSTERBERG"), &terms("åsa öst")));
        assert!(terms(" \t ").is_empty());
        assert!(matches("anything", &[]));
    }

    #[test]
    fn channels_from_the_active_one() {
        assert_eq!(channel_order(2, 4).collect::<Vec<_>>(), [2, 3, 0, 1]);
        assert_eq!(channel_order(0, 1).collect::<Vec<_>>(), [0]);
        assert_eq!(channel_order(0, 0).count(), 0);
    }

    #[test]
    fn find_keeps_candidate_order() {
        let c = |channel, index, hay: &str| Candidate { channel, index, id: index as i64, hay: hay.into() };
        let cands = [c(1, 0, "apple pie"), c(1, 1, "banana"), c(0, 0, "apple"), c(0, 3, "pineapple")];
        assert_eq!(find(&cands, &terms("apple")), [0, 2, 3]);
        assert_eq!(find(&cands, &terms("pie apple")), [0]);
        assert_eq!(find(&cands, &[]), Vec::<usize>::new());
    }
}
