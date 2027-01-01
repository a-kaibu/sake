//! 一行の命令の読み取り。

use kome::Duration;
use sake_scene::keys::Chord;
use sake_scene::{Selector, Text};

use super::millis;

/// 一行の命令。
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Line {
    Tree,
    Read(Selector),
    Act(Action),
    Quit,
}

/// プログラムを進める命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Action {
    Click(Selector),
    Type(Vec<u16>),
    Key(Chord),
    Set(Selector, Vec<u16>),
    Menu(Vec<Text>),
    Wait(Duration),
}

pub(crate) fn parse(line: &str) -> Result<Line, String> {
    // 打つ文字は、前後の空白も打つ。
    if let Some(text) = line.trim_start().strip_prefix("type ") {
        return typed(text).map(|units| Line::Act(Action::Type(units)));
    }
    if let Some(rest) = line.trim_start().strip_prefix("set ") {
        let (selector, text) = leading(rest.trim_start())?;
        // 名指しと文字の間の空白は一つ。残りはそのまま入れる文字。
        let text = text.strip_prefix(' ').ok_or_else(|| format!("set <名指し> <文字>: {line}"))?;
        return Ok(Line::Act(Action::Set(selector, text.encode_utf16().collect())));
    }
    let line = line.trim();
    let (word, rest) = line.split_once(' ').unwrap_or((line, ""));
    match (word, rest.trim()) {
        ("tree", "") => Ok(Line::Tree),
        ("quit", "") => Ok(Line::Quit),
        ("key", chord) => chord.parse().map(|chord| Line::Act(Action::Key(chord))).map_err(|_| format!("キーを読めない: {chord} (Enter・ctrl+s・shift+Tab)")),
        ("menu", path) => names(path).map(|path| Line::Act(Action::Menu(path))),
        ("click", target) => selector(target).map(|target| Line::Act(Action::Click(target))),
        ("read", target) => selector(target).map(Line::Read),
        ("wait", time) => time.parse().map(|count| Line::Act(Action::Wait(millis(count)))).map_err(|error| format!("ミリ秒の値 {time}: {error}")),
        _ => Err(format!("知らない命令: {line} (tree・click <名指し>・menu <名前>…・type <文字>・key <キー>・set <名指し> <文字>・read <名指し>・wait <ミリ秒>・quit)")),
    }
}

/// 名指し一つ。
pub(crate) fn selector(text: &str) -> Result<Selector, String> {
    text.parse().map_err(|_| format!("名指しを読めない: {text} (#65540・button \"OK\"・\"OK\")"))
}

/// 引用符で始まる `text` の、閉じる引用符の次の位置。
fn quoted_end(text: &str) -> Option<usize> {
    // 名前の中の引用符は \" で、閉じる引用符は直前が \ でない。
    let mut escaped = false;
    let closed = text.char_indices().skip(1).find(|&(_, letter)| {
        let closes = letter == '"' && !escaped;
        escaped = letter == '\\' && !escaped;
        closes
    });
    closed.map(|(at, _)| at.saturating_add(1))
}

/// `text` の先頭の名指しと、その後の残り。
fn leading(text: &str) -> Result<(Selector, &str), String> {
    let end = if text.starts_with('#') {
        Some(text.find(' ').unwrap_or(text.len()))
    } else {
        text.find('"').and_then(|quote| quoted_end(text.get(quote..)?).map(|end| quote.saturating_add(end)))
    };
    let (head, rest) = end.and_then(|end| text.split_at_checked(end)).ok_or_else(|| format!("名指しを読めない: {text}"))?;
    selector(head).map(|found| (found, rest))
}

/// `menu` の命令の名前の列 (`"File" "Open"`)。
fn names(path: &str) -> Result<Vec<Text>, String> {
    let unreadable = || format!("メニューの名前を読めない: {path} (\"File\" \"Open\")");
    let mut rest = path.trim();
    let mut found = Vec::new();
    while !rest.is_empty() {
        let (quoted, after) = rest.split_at(quoted_end(rest).ok_or_else(unreadable)?);
        match quoted.parse() {
            Ok(Selector::Named { role: None, name }) => found.push(name),
            Ok(Selector::Named { role: Some(_), .. } | Selector::Id(_)) | Err(sake_scene::Unreadable) => return Err(unreadable()),
        }
        rest = after.trim_start();
    }
    if found.is_empty() { Err(unreadable()) } else { Ok(found) }
}

/// `type` の命令の文字。
fn typed(text: &str) -> Result<Vec<u16>, String> {
    if text.chars().all(|letter| letter == ' ' || letter.is_ascii_graphic()) {
        Ok(text.encode_utf16().collect())
    } else {
        Err(format!("打てるのは ASCII の印字できる文字: {text:?}"))
    }
}
