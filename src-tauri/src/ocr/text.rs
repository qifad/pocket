//! Turning OCR lines into readable text. Pure functions, unit-tested.

use serde::Serialize;

#[derive(Serialize, Clone, Debug, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x3000..=0x303F | 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF)
}

/// The Chinese recogniser puts a space between every CJK character ("你 好 ，世 界");
/// drop spaces that sit between two CJK characters, keep the ones around Latin words.
pub fn tidy_line(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == ' ' {
            let prev = out.chars().last();
            let next = chars[i + 1..].iter().find(|c| **c != ' ').copied();
            if prev.is_some_and(is_cjk) && next.is_some_and(is_cjk) {
                continue;
            }
            if prev == Some(' ') {
                continue;
            }
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// Share of CJK characters among non-space characters.
pub fn cjk_ratio(s: &str) -> f32 {
    let (mut cjk, mut all) = (0usize, 0usize);
    for c in s.chars().filter(|c| !c.is_whitespace()) {
        all += 1;
        if is_cjk(c) {
            cjk += 1;
        }
    }
    if all == 0 { 0.0 } else { cjk as f32 / all as f32 }
}

/// A line with letters and (almost) no CJK — the Chinese recogniser tends to split such
/// words ("You ca n hear"), so these are better taken from the English recogniser.
pub fn is_latin_line(s: &str) -> bool {
    s.chars().any(|c| c.is_ascii_alphabetic()) && cjk_ratio(s) < 0.05
}

/// For mixed screenshots: replace Latin-only lines from the primary (e.g. Chinese) pass with
/// the English pass's line at the same vertical position. Returns how many lines changed.
pub fn prefer_latin(primary: &mut [Line], en: &[Line]) -> usize {
    let mut changed = 0;
    for l in primary.iter_mut().filter(|l| is_latin_line(&l.text)) {
        let best = en
            .iter()
            .filter(|e| is_latin_line(&e.text))
            .map(|e| {
                let overlap = (l.y + l.h).min(e.y + e.h) - l.y.max(e.y);
                (overlap / l.h.min(e.h).max(1.0), e)
            })
            .filter(|(o, _)| *o > 0.5)
            .max_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((_, e)) = best {
            if e.text != l.text {
                l.text = e.text.clone();
                changed += 1;
            }
        }
    }
    changed
}

/// One line per OCR line, as seen on screen.
pub fn raw_text(lines: &[Line]) -> String {
    lines.iter().map(|l| l.text.as_str()).collect::<Vec<_>>().join("\n")
}

/// Hard-wrapped lines (wikis, game tooltips, error dialogs) re-flowed into paragraphs.
/// A new paragraph starts where the vertical gap is clearly bigger than the line spacing.
pub fn merged_text(lines: &[Line]) -> String {
    if lines.is_empty() {
        return String::new();
    }
    let mut heights: Vec<f32> = lines.iter().map(|l| l.h.max(1.0)).collect();
    heights.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let line_h = heights[heights.len() / 2];
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if i == 0 {
            out.push_str(&l.text);
            continue;
        }
        let prev = &lines[i - 1];
        let gap = l.y - (prev.y + prev.h);
        if gap > line_h * 0.9 {
            out.push('\n');
            out.push_str(&l.text);
            continue;
        }
        let last = out.chars().last();
        let first = l.text.chars().next();
        if last == Some('-') && first.is_some_and(|c| c.is_lowercase()) {
            out.pop(); // re-join a hyphenated word
        } else if !(last.is_some_and(is_cjk) || first.is_some_and(is_cjk)) {
            out.push(' ');
        }
        out.push_str(&l.text);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, y: f32) -> Line {
        Line { text: text.into(), x: 0.0, y, w: 100.0, h: 16.0 }
    }

    #[test]
    fn tidies_cjk_spacing() {
        assert_eq!(tidy_line("你 好 ， 世 界"), "你好，世界");
        assert_eq!(tidy_line("使用 Godot 4 引 擎"), "使用 Godot 4 引擎");
        assert_eq!(tidy_line("Hello  world "), "Hello world");
    }

    #[test]
    fn merges_wrapped_lines_and_keeps_paragraphs() {
        let lines = vec![
            line("Celestial Sigil", 0.0),
            line("Summons the impending doom.", 40.0),
            line("Can only be used after defea-", 60.0),
            line("ting the Lunatic Cultist.", 80.0),
        ];
        assert_eq!(merged_text(&lines), "Celestial Sigil\nSummons the impending doom. Can only be used after defeating the Lunatic Cultist.");
        assert_eq!(raw_text(&lines).lines().count(), 4);
    }

    #[test]
    fn mixed_lines_take_english_pass_for_latin_text() {
        let mut zh = vec![line("You ca n hear them serenade", 0.0), line("你能听见他们唱着夜曲", 20.0)];
        let en = vec![line("You can hear them serenade", 1.0), line("??? ? ?", 21.0)];
        assert_eq!(prefer_latin(&mut zh, &en), 1);
        assert_eq!(zh[0].text, "You can hear them serenade");
        assert_eq!(zh[1].text, "你能听见他们唱着夜曲");
        assert!(is_latin_line("Godot 4.3"));
        assert!(!is_latin_line("Godot 引擎"));
    }

    #[test]
    fn joins_chinese_lines_without_spaces() {
        let lines = vec![line("月之领主现在会在血月", 0.0), line("之后降临。", 20.0)];
        assert_eq!(merged_text(&lines), "月之领主现在会在血月之后降临。");
        assert!(cjk_ratio("月之领主 ok") > 0.5);
        assert_eq!(cjk_ratio("hello"), 0.0);
    }
}
