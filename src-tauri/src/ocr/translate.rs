//! Free, keyless machine translation. The text is sent to the provider over the network.
//!
//! Providers are tried in order: Google's public web endpoint (best quality; in mainland China
//! usually needs a proxy — the Windows system proxy is honoured), then MyMemory.
//! (Microsoft Edge's keyless endpoint was the original plan but has been retired: it returns 404.)

use std::{sync::OnceLock, time::Duration};

use serde::Serialize;
use serde_json::Value;

use super::text::cjk_ratio;

const MAX_CHARS: usize = 5_000;
/// MyMemory's anonymous limit per request.
const MYMEMORY_MAX: usize = 480;

#[derive(Serialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Translation {
    pub text: String,
    pub from: String,
    pub to: String,
    /// Display name of the service that produced the result.
    pub provider: String,
}

fn client() -> &'static reqwest::Client {
    static C: OnceLock<reqwest::Client> = OnceLock::new();
    C.get_or_init(|| reqwest::Client::builder().user_agent(concat!("Pocket/", env!("CARGO_PKG_VERSION"))).timeout(Duration::from_secs(10)).build().expect("http client"))
}

fn short(e: &reqwest::Error) -> String {
    if e.is_timeout() { "请求超时".into() } else if e.is_connect() { "无法连接".into() } else { e.to_string() }
}

/// Chinese text goes to English, everything else to Simplified Chinese.
pub fn target_for(text: &str) -> &'static str {
    if cjk_ratio(text) > 0.3 { "en" } else { "zh-CN" }
}

/// Google's response: [[["译文", "原文", ...], ...], null, "en", ...]
fn parse_google(v: &Value) -> Option<(String, String)> {
    let text: String = v.get(0)?.as_array()?.iter().filter_map(|seg| seg.get(0)?.as_str()).collect();
    let from = v.get(2).and_then(Value::as_str).unwrap_or("").to_string();
    (!text.is_empty()).then_some((text, from))
}

async fn google(text: &str, to: &str) -> Result<(String, String), String> {
    let resp = client()
        .post("https://translate.googleapis.com/translate_a/single")
        .query(&[("client", "gtx"), ("sl", "auto"), ("tl", to), ("dt", "t")])
        .form(&[("q", text)])
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("Google：{}", short(&e)))?;
    let v: Value = resp.json().await.map_err(|e| format!("Google：结果无法解析（{e}）"))?;
    parse_google(&v).ok_or_else(|| "Google：结果为空".into())
}

async fn mymemory(text: &str, to: &str) -> Result<(String, String), String> {
    let from = if to == "en" { "zh-CN" } else { "Autodetect" };
    let q: String = text.chars().take(MYMEMORY_MAX).collect();
    let pair = format!("{from}|{to}");
    let v: Value = client()
        .get("https://api.mymemory.translated.net/get")
        .query(&[("q", q.as_str()), ("langpair", pair.as_str())])
        .send()
        .await
        .and_then(|r| r.error_for_status())
        .map_err(|e| format!("MyMemory：{}", short(&e)))?
        .json()
        .await
        .map_err(|e| format!("MyMemory：结果无法解析（{e}）"))?;
    if v.get("quotaFinished").and_then(Value::as_bool) == Some(true) {
        return Err("MyMemory：今日免费额度已用完".into());
    }
    let t = v.pointer("/responseData/translatedText").and_then(Value::as_str).unwrap_or("").to_string();
    if t.is_empty() { Err("MyMemory：结果为空".into()) } else { Ok((t, String::new())) }
}

/// Split text into runs of consecutive lines that translate in the same direction, so a
/// bilingual screenshot gets its English lines into Chinese and its Chinese lines into English
/// (sent as one block, the provider detects a single source language and skips the rest).
/// Blank lines stay attached to the run they're in.
pub fn plan(text: &str) -> Vec<(String, &'static str)> {
    let mut runs: Vec<(String, &'static str)> = Vec::new();
    for line in text.split('\n') {
        let dir = if line.trim().is_empty() { None } else { Some(target_for(line)) };
        match (runs.last_mut(), dir) {
            (Some((buf, d)), Some(nd)) if *d == nd => { buf.push('\n'); buf.push_str(line); }
            (Some((buf, _)), None) => { buf.push('\n'); }
            (_, Some(nd)) => runs.push((line.to_string(), nd)),
            (None, None) => {}
        }
    }
    runs
}

async fn translate_one(text: &str, to: &str) -> Result<(String, String, &'static str), String> {
    let mut errors = Vec::new();
    match google(text, to).await {
        Ok((t, from)) => return Ok((t, from, "Google 翻译")),
        Err(e) => errors.push(e),
    }
    match mymemory(text, to).await {
        Ok((t, from)) => return Ok((t, from, "MyMemory")),
        Err(e) => errors.push(e),
    }
    Err(format!("翻译失败：{}", errors.join("；")))
}

pub async fn translate(text: &str) -> Result<Translation, String> {
    let text: String = text.chars().take(MAX_CHARS).collect();
    let runs = plan(&text);
    if runs.is_empty() {
        return Ok(Translation { text: String::new(), from: String::new(), to: target_for(&text).into(), provider: String::new() });
    }
    let mut out = Vec::new();
    let (mut froms, mut tos, mut provider) = (Vec::<String>::new(), Vec::<String>::new(), "");
    for (chunk, to) in &runs {
        let trailing = chunk.len() - chunk.trim_end_matches('\n').len();
        let (t, from, p) = translate_one(chunk.trim_end_matches('\n'), to).await?;
        out.push(format!("{}{}", t.trim_end(), "\n".repeat(trailing)));
        if !from.is_empty() && !froms.contains(&from) { froms.push(from); }
        if !tos.contains(&to.to_string()) { tos.push(to.to_string()); }
        provider = p;
    }
    Ok(Translation { text: out.join("\n").trim_end().to_string(), from: froms.join("+"), to: tos.join("+"), provider: provider.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_direction_by_script() {
        assert_eq!(target_for("Summons the impending doom."), "zh-CN");
        assert_eq!(target_for("召唤迫在眉睫的末日"), "en");
        assert_eq!(target_for("Godot 引擎的物理设置"), "en");
    }

    #[test]
    fn plans_bilingual_text_by_line() {
        let p = plan("Summons the impending doom.\nCan only be used after\n月之领主现在会降临。\n\nBoss fight");
        assert_eq!(p.len(), 3);
        assert_eq!(p[0], ("Summons the impending doom.\nCan only be used after".to_string(), "zh-CN"));
        assert_eq!(p[1], ("月之领主现在会降临。\n".to_string(), "en"));
        assert_eq!(p[2], ("Boss fight".to_string(), "zh-CN"));
        assert!(plan("  \n ").is_empty());
    }

    #[test]
    fn parses_google_segments() {
        let v: Value = serde_json::from_str(r#"[[["召唤即将到来的厄运。","Summons the impending doom.",null],["第二句。","Second.",null]],null,"en"]"#).unwrap();
        assert_eq!(parse_google(&v), Some(("召唤即将到来的厄运。第二句。".into(), "en".into())));
        assert_eq!(parse_google(&serde_json::json!([[]])), None);
    }
}
