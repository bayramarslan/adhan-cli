/// Turkish-aware case folding for search. U+0130 lowercases to
/// `i` + combining dot (U+0307) in Rust, so plain `i` would never match
/// it; this maps it (and other Turkish letters) to their ASCII base.
pub fn fold_tr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        let lc = match c {
            '\u{130}' => 'i',
            'I' => '\u{131}',
            _ => c,
        };
        for l in lc.to_lowercase() {
            out.push(match l {
                '\u{fc}' => 'u',
                '\u{f6}' => 'o',
                '\u{15f}' => 's',
                '\u{e7}' => 'c',
                '\u{11f}' => 'g',
                '\u{131}' => 'i',
                '\u{e2}' => 'a',
                '\u{ee}' => 'i',
                '\u{fb}' => 'u',
                other => other,
            });
        }
    }
    out
}

/// Score of `pattern` as a subsequence of `item`; substring matches score higher.
pub fn fuzzy_score_tr(item_folded: &str, pattern_folded: &str) -> Option<i64> {
    if pattern_folded.is_empty() {
        return Some(0);
    }
    if let Some(pos) = item_folded.find(pattern_folded) {
        return Some(1000 - pos as i64 - item_folded.len() as i64 / 16);
    }
    let mut it = item_folded.chars();
    for pc in pattern_folded.chars() {
        match it.by_ref().find(|&c| c == pc) {
            Some(_) => {}
            None => return None,
        }
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn turkish_fold() {
        assert_eq!(fold_tr("\u{130}stanbul"), "istanbul");
        assert_eq!(fold_tr("I\u{11f}d\u{131}r"), "igdir");
        assert_eq!(fold_tr("T\u{fc}rkiye"), "turkiye");
        assert_eq!(fold_tr("\u{15e}anl\u{131}urfa"), "sanliurfa");
        assert_eq!(fold_tr("\u{130}STANBUL"), "istanbul");
        assert_eq!(fold_tr("Ankara"), "ankara");
    }
    #[test]
    fn turkish_fuzzy_match() {
        assert!(fuzzy_score_tr(&fold_tr("\u{130}stanbul (34)"), &fold_tr("i")).is_some());
        assert!(fuzzy_score_tr(&fold_tr("\u{130}stanbul (34)"), &fold_tr("\u{130}ST")).is_some());
        assert!(
            fuzzy_score_tr(&fold_tr("I\u{11f}d\u{131}r"), &fold_tr("\u{131}\u{11f}")).is_some()
        );
        assert!(fuzzy_score_tr(&fold_tr("T\u{fc}rkiye (TR)"), &fold_tr("turkiye")).is_some());
        assert!(fuzzy_score_tr(&fold_tr("\u{15e}anl\u{131}urfa"), &fold_tr("sanli")).is_some());
        assert!(fuzzy_score_tr(&fold_tr("\u{130}stanbul"), &fold_tr("xyz")).is_none());
        let a = fuzzy_score_tr("istanbul", "ist").unwrap();
        let b = fuzzy_score_tr("i...s...t", "ist").unwrap();
        assert!(a > b);
    }
}
