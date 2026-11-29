//! Query parsing and file-name scoring. Pure functions, no I/O.

use pinyin::ToPinyin;

#[derive(Debug, Default, PartialEq)]
pub struct Query {
    /// Lower-cased search terms; every term must match the name (or its pinyin initials).
    pub terms: Vec<String>,
    /// Lower-cased extensions without the dot, from `ext:png,jpg` or `*.png`.
    pub exts: Vec<String>,
    pub dirs_only: bool,
    pub files_only: bool,
}

impl Query {
    pub fn is_empty(&self) -> bool {
        self.terms.is_empty() && self.exts.is_empty()
    }
}

pub fn parse(q: &str) -> Query {
    let mut out = Query::default();
    for tok in q.split_whitespace() {
        let lower = tok.to_lowercase();
        if let Some(list) = lower.strip_prefix("ext:") {
            out.exts.extend(list.split(',').map(|e| e.trim_start_matches('.').to_string()).filter(|e| !e.is_empty()));
        } else if let Some(ext) = lower.strip_prefix("*.") {
            if !ext.is_empty() {
                out.exts.push(ext.to_string());
            }
        } else if lower == "folder:" || lower == "dir:" {
            out.dirs_only = true;
        } else if lower == "file:" {
            out.files_only = true;
        } else {
            out.terms.push(lower);
        }
    }
    out
}

/// Pinyin initials for names that contain Chinese ("月之领主.png" -> "yzlz.png"); None otherwise.
pub fn pinyin_initials(name: &str) -> Option<String> {
    if !name.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)) {
        return None;
    }
    let mut out = String::with_capacity(name.len());
    for (c, p) in name.chars().zip(name.to_pinyin()) {
        match p {
            Some(p) => out.push_str(p.first_letter()),
            None => out.extend(c.to_lowercase()),
        }
    }
    Some(out)
}

/// ASCII-case-insensitive substring search; `needle` must already be lower-case.
pub fn find_ci(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    if needle.len() > hay.len() {
        return None;
    }
    let first = needle[0];
    (0..=hay.len() - needle.len()).find(|&i| {
        hay[i].to_ascii_lowercase() == first && hay[i + 1..i + needle.len()].iter().zip(&needle[1..]).all(|(a, b)| a.to_ascii_lowercase() == *b)
    })
}

fn is_boundary(b: u8) -> bool {
    matches!(b, b' ' | b'_' | b'-' | b'.' | b'(' | b'[' | b'@' | b'+')
}

/// Score offset for abbreviation-only matches, so they always rank after every name that
/// contains the query directly — even after frecency and depth adjustments.
pub const ACRONYM_TIER: i32 = -5000;

/// Initial letters of the words in `name` (ASCII letters/digits only), e.g.
/// "Hearts of Iron IV" -> "hoii", "MoonLordBoss.png" -> "mlbp", "hoi4_mod" -> "h4m".
/// Word starts: first char, after a separator, a lower->upper case change, or a letter<->digit change.
fn initials(name: &str, buf: &mut [u8; 48]) -> usize {
    let b = name.as_bytes();
    let mut n = 0;
    for i in 0..b.len() {
        let c = b[i];
        if !c.is_ascii_alphanumeric() {
            continue;
        }
        let start = i == 0 || {
            let p = b[i - 1];
            !p.is_ascii_alphanumeric()
                || (p.is_ascii_lowercase() && c.is_ascii_uppercase())
                || (p.is_ascii_alphabetic() != c.is_ascii_alphabetic())
        };
        if start {
            if n == buf.len() {
                break;
            }
            buf[n] = c.to_ascii_lowercase();
            n += 1;
        }
    }
    n
}

/// Abbreviation match: `term` (lower-case, 2+ chars) found in the name's word initials.
/// Returns a small score: prefix of the initials beats a match further in.
fn acronym(name: &str, term: &[u8]) -> Option<i32> {
    if term.len() < 2 || !term.iter().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let mut buf = [0u8; 48];
    let n = initials(name, &mut buf);
    let p = find_ci(&buf[..n], term)?;
    Some(if p == 0 { 80 + (term.len() as i32 * 10) - (n as i32 - term.len() as i32) * 2 } else { 40 })
}

fn extension(name: &str) -> Option<&str> {
    let i = name.rfind('.')?;
    (i > 0).then(|| &name[i + 1..])
}

/// Score a file name against the query; `None` means it does not match.
/// Higher is better: whole-name > prefix > word start > anywhere, shorter names win ties.
pub fn score(name: &str, py: Option<&str>, q: &Query, is_dir: bool) -> Option<i32> {
    if q.is_empty() || (q.dirs_only && !is_dir) || (q.files_only && is_dir) {
        return None;
    }
    if !q.exts.is_empty() {
        let ext = extension(name)?;
        if is_dir || !q.exts.iter().any(|e| e.eq_ignore_ascii_case(ext)) {
            return None;
        }
    }
    let bytes = name.as_bytes();
    let mut total = 0;
    let mut abbreviated = false;
    for t in &q.terms {
        let tb = t.as_bytes();
        let s = if let Some(p) = find_ci(bytes, tb) {
            if p == 0 && bytes.len() == tb.len() {
                1000
            } else if p == 0 {
                500
            } else if is_boundary(bytes[p - 1]) {
                250
            } else {
                100
            }
        } else if let Some(p) = py.and_then(|py| find_ci(py.as_bytes(), tb)) {
            if p == 0 { 300 } else { 150 }
        } else if let Some(s) = acronym(name, tb) {
            abbreviated = true;
            s
        } else {
            return None;
        };
        total += s;
    }
    if q.terms.is_empty() {
        total = 100; // extension-only query
    }
    // Whole-name match without the extension ("readme" vs "README.md") is nearly as good as exact.
    if let [t] = q.terms.as_slice() {
        if let Some(ext) = extension(name) {
            if name.len() - ext.len() - 1 == t.len() && find_ci(bytes, t.as_bytes()) == Some(0) {
                total += 300;
            }
        }
    }
    total -= (name.chars().count() as i32).min(120) / 2;
    if is_dir {
        total += 15;
    }
    if abbreviated {
        total += ACRONYM_TIER;
    }
    Some(total)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(name: &str, q: &str) -> Option<i32> {
        score(name, pinyin_initials(name).as_deref(), &parse(q), false)
    }

    #[test]
    fn parses_filters() {
        let q = parse("Moon ext:PNG,.jpg *.gd folder:");
        assert_eq!(q.terms, ["moon"]);
        assert_eq!(q.exts, ["png", "jpg", "gd"]);
        assert!(q.dirs_only);
        assert!(parse("   ").is_empty());
    }

    #[test]
    fn case_insensitive_and_ranked() {
        let exact = s("moon", "moon").unwrap();
        let stem = s("Moon.cs", "moon").unwrap();
        let prefix = s("Moonrealm.cs", "moon").unwrap();
        let word = s("boss_moon_lord.png", "moon").unwrap();
        let inner = s("honeymoon.txt", "moon").unwrap();
        assert!(exact > stem && stem > prefix && prefix > word && word > inner, "{exact} {stem} {prefix} {word} {inner}");
        assert_eq!(s("sun.png", "moon"), None);
    }

    #[test]
    fn all_terms_must_match() {
        assert!(s("moon_boss_sheet.png", "boss moon").is_some());
        assert!(s("moon_boss_sheet.png", "boss sun").is_none());
    }

    #[test]
    fn extension_filter() {
        assert!(s("a.PNG", "ext:png").is_some());
        assert!(s("a.png", "ext:jpg").is_none());
        assert!(s("noext", "*.png").is_none());
        assert!(score("pics.png", None, &parse("ext:png"), true).is_none()); // folders never match ext filters
    }

    #[test]
    fn pinyin_initials_match_chinese_names() {
        assert_eq!(pinyin_initials("月之领主.png").as_deref(), Some("yzlz.png"));
        assert_eq!(pinyin_initials("Moon"), None);
        assert!(s("月之领主.png", "yzlz").is_some());
        assert!(s("月之领主.png", "领主").is_some());
        assert!(s("测试Test", "cst").is_some());
    }

    #[test]
    fn abbreviations_match_but_rank_after_direct_hits() {
        let mut buf = [0u8; 48];
        let n = initials("Hearts of Iron IV", &mut buf);
        assert_eq!(&buf[..n], b"hoii");
        let n = initials("MoonLordBoss_v2.png", &mut buf);
        assert_eq!(&buf[..n], b"mlbv2p");

        let abbr = s("Hearts of Iron IV", "hoi").expect("hoi should match Hearts of Iron IV");
        let direct = s("hoist_rope_long_name_for_testing.txt", "hoi").unwrap();
        assert!(direct > abbr, "direct {direct} must beat abbreviation {abbr}");
        assert!(abbr < ACRONYM_TIER / 2);
        // tighter abbreviation (whole initials) ranks above a looser one
        assert!(s("Hearts of Iron", "hoi").unwrap() > s("Hearts of Iron IV", "hoi").unwrap());
        assert!(s("Hearts of Iron IV", "h").is_some()); // single letters still match as substring
        assert!(s("Hearts of Iron IV", "hx").is_none());
        // mixes with other terms
        assert!(s("Hearts of Iron IV", "hoi iron").is_some());
    }

    #[test]
    fn find_ci_handles_edges() {
        assert_eq!(find_ci(b"ABC", b"bc"), Some(1));
        assert_eq!(find_ci(b"ab", b"abc"), None);
        assert_eq!(find_ci("中文.txt".as_bytes(), "文".as_bytes()), Some(3));
    }
}
