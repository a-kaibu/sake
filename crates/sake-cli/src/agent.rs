//! `sake agent <実行ファイル>`: 画面を文字の木で読み、部品を名指しで押す。画面の絵は使わない。
//!
//! 標準入力の一行が一つの命令で、答えは標準出力に書き、`.` だけの行で終わる。ゲストの標準出力は標準エラーへ出る。
//! 時計は仮想の時刻で、命令を受けるたびにゲストが次の入力を待つまで ([`Rest::Settled`]) 進めるので、待ち時間を置かなくてよく、
//! 同じ命令の列は同じ実行になる。
//!
//! - `tree`: 画面の木 ([`sake_scene::Scene`])。
//! - `click <名指し>`: 部品を押して、その後の木。名指しは `#65540`・`button "OK"`・`"OK"` ([`Selector`])。
//! - `menu "File" "Open"`: メニューの項目を行から順に名前で選んで、その後の木。開いたメニューがあれば、その中から選ぶ。
//!   行の項目はマウスで押し、開いたメニューの中は下向きの矢印と Enter で選ぶ。途中の名前を選べなければ、開いたメニューは開いたままになる。
//! - `type <文字>`: フォーカスのある入力欄のキャレットの所に文字を打って、その後の木。入力欄は `click` でフォーカスを移して、押した
//!   所 (中央) にキャレットを置く (AppKit の欄は文字の後ろに打つ)。打てるのは ASCII の印字できる文字で、行の残りがそのまま
//!   文字になる。
//! - `set <名指し> <文字>`: 欄の中身を文字で置き換えて、その後の木 (アクセシビリティの値の設定。AppKit の欄)。
//! - `read <名指し>`: 部品の値 (値の無い部品は名前) を一行で書く。
//! - `wait <ミリ秒>`: 仮想の時刻を進めて、その後の木。
//! - `quit`: やめる。
//!
//! 実行を始めた所でも木を一つ書く。ゲストが終われば `exited <終了コード>` を書いて終わる。

//!
//! 命令の読み取りと答えの形は OS に依らない。実行する側は [`Screen`] を実装する (Windows は [`windows`]、X11 を使う Linux は
//! [`linux`]、AppKit を使う Mac は [`mac`])。

pub(crate) mod linux;
pub(crate) mod mac;
pub(crate) mod windows;

use std::io::{BufRead, Write};

use kome::{Duration, Instant};
use sake_scene::{Element, Id, MenuMiss, MenuStep, Miss, Point, Reach, Scene, Selector, Text};

/// `count` ミリ秒 (u64 のナノ秒の上限で止まる)。
const fn millis(count: u64) -> Duration {
    Duration::from_nanos(count.saturating_mul(1_000_000))
}

/// `time` の `span` 後。
const fn after(time: Instant, span: Duration) -> Instant {
    Instant::from_nanos(time.nanos().saturating_add(span.nanos()))
}

/// 画面を読んで操作できる、実行中のプログラム。
pub(crate) trait Screen: Sized {
    /// 終わった実行。
    type Ended;

    /// 今の画面の木。
    fn scene(&mut self) -> Scene;

    /// 仮想の時刻。
    fn now(&self) -> Instant;

    /// 部品を押す入力を渡す。
    fn click(&mut self, on: Press) -> Result<(), String>;

    /// 下向きの矢印を `downs` 回と Enter を打つ入力を渡す。
    fn choose(&mut self, downs: u32) -> Result<(), String>;

    /// 文字を打つ入力を渡す。
    fn type_text(&mut self, units: &[u16]) -> Result<(), String>;

    /// 部品 `id` の欄の中身を `units` で置き換える。
    fn set(&mut self, id: Id, units: &[u16]) -> Result<(), String>;

    /// プログラムが入力を待つまで (`until` があれば、その時刻を過ぎてから) 進める。真偽は落ち着いたか。
    fn settle(self, until: Instant) -> Result<(Self, bool), Box<Self::Ended>>;

    /// 実行をやめる。
    fn close(self);

    /// 終わり方の一行。
    fn ending(ended: &Self::Ended) -> String;

    /// 終わった実行の、shell と同じ終了コード。
    fn status(ended: &Self::Ended) -> u8;
}

/// 押す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Press {
    /// 画面の点 (左のボタンで押して離す)。
    At(Point),
    /// 名指しで押す部品。
    Element(Id),
}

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
        ("menu", path) => names(path).map(|path| Line::Act(Action::Menu(path))),
        ("click", target) => selector(target).map(|target| Line::Act(Action::Click(target))),
        ("read", target) => selector(target).map(Line::Read),
        ("wait", time) => time.parse().map(|count| Line::Act(Action::Wait(millis(count)))).map_err(|error| format!("ミリ秒の値 {time}: {error}")),
        _ => Err(format!("知らない命令: {line} (tree・click <名指し>・menu <名前>…・type <文字>・set <名指し> <文字>・read <名指し>・wait <ミリ秒>・quit)")),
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

/// メニュー `screen` の名前 `name` の項目を選ぶ入力を渡す。
fn pick(screen: &mut impl Screen, name: &Text, opened: bool) -> Result<(), String> {
    let step = screen.scene().menu_step(name, opened).map_err(|miss| match miss {
        MenuMiss::Nothing => format!("メニューに {name} が無い"),
        MenuMiss::Several => format!("メニューに {name} が複数ある"),
        MenuMiss::Disabled => format!("{name} は使えない状態"),
        MenuMiss::Unreachable => format!("{name} は隠れているか画面の外にある"),
        MenuMiss::Closed => format!("{name} を選ぶメニューが開いていない"),
    })?;
    match step {
        MenuStep::Click(at) => screen.click(Press::At(at)),
        MenuStep::Choose { downs } => screen.choose(downs),
    }
}

/// `type` の命令の文字。
fn typed(text: &str) -> Result<Vec<u16>, String> {
    if text.chars().all(|letter| letter == ' ' || letter.is_ascii_graphic()) {
        Ok(text.encode_utf16().collect())
    } else {
        Err(format!("打てるのは ASCII の印字できる文字: {text:?}"))
    }
}

/// `selector` の部品。
fn found<'a>(scene: &'a Scene, selector: &Selector) -> Result<&'a Element, String> {
    scene.find(selector).map_err(|miss| match miss {
        Miss::Nothing => format!("{selector} に合う部品が無い"),
        Miss::Several(ids) => format!("{selector} に合う部品が複数ある: {}", ids.iter().map(|id| format!("#{}", id.0)).collect::<Vec<_>>().join(" ")),
    })
}

/// `selector` の部品の値 (値の無い部品は名前) の UTF-8 (対になっていないサロゲートは WTF-8)。
pub(crate) fn value(scene: &Scene, selector: &Selector) -> Result<Vec<u8>, String> {
    Ok(found(scene, selector)?.value().to_wtf8())
}

/// `selector` の部品を押す点。
fn target(scene: &Scene, selector: &Selector) -> Result<Press, String> {
    let element = found(scene, selector)?;
    match element.reach {
        Reach::At(point) => Ok(Press::At(point)),
        Reach::Press => Ok(Press::Element(element.id)),
        Reach::Covered => Err(format!("{selector} は別のウィンドウに隠れている")),
        Reach::OffScreen => Err(format!("{selector} は画面の外にある")),
        Reach::Disabled => Err(format!("{selector} は使えない状態")),
        Reach::Inert => Err(format!("{selector} は押せる部品でない")),
    }
}

/// 命令を一つ実行した後。
pub(crate) enum Done<S: Screen> {
    /// 進めた。真偽は落ち着いたか。
    Moved(S, bool),
    /// 命令を断った。画面はそのまま。
    Refused(S, String),
    /// プログラムが終わった。
    Ended(Box<S::Ended>),
}

/// `action` の入力を渡して、プログラムが次の入力を待つまで進める。
pub(crate) fn perform<S: Screen>(mut screen: S, action: &Action) -> Done<S> {
    let until = match action {
        Action::Click(selector) => target(&screen.scene(), selector).and_then(|at| screen.click(at)).map(|()| Instant::ZERO),
        Action::Menu(path) => {
            let mut chosen = Ok(Instant::ZERO);
            for (index, name) in path.iter().enumerate() {
                // 前の名前を選んだ後は、ゲストがメニューを開き終えるまで進める。
                if index > 0 {
                    screen = match screen.settle(Instant::ZERO) {
                        Ok((next, _)) => next,
                        Err(ended) => return Done::Ended(ended),
                    };
                }
                if let Err(message) = pick(&mut screen, name, index > 0) {
                    chosen = Err(message);
                    break;
                }
            }
            chosen
        }
        Action::Type(units) => screen.type_text(units).map(|()| Instant::ZERO),
        Action::Set(selector, units) => found(&screen.scene(), selector).map(|element| element.id).and_then(|id| screen.set(id, units)).map(|()| Instant::ZERO),
        Action::Wait(span) => Ok(after(screen.now(), *span)),
    };
    match until {
        Err(message) => Done::Refused(screen, message),
        Ok(until) => match screen.settle(until) {
            Ok((next, settled)) => Done::Moved(next, settled),
            Err(ended) => Done::Ended(ended),
        },
    }
}

/// 始めた実行 `started` に、`commands` の命令を `answers` で答える。終わった実行があれば返す。
///
/// # Errors
///
/// 命令を読めないか、答えを書けない。
pub(crate) fn serve<S: Screen>(started: Result<S, Box<S::Ended>>, commands: impl BufRead, mut answers: impl Write) -> std::io::Result<Option<Box<S::Ended>>> {
    let (mut screen, settled) = match started.and_then(|screen| screen.settle(Instant::ZERO)) {
        Ok(settled) => settled,
        Err(ended) => return report::<S>(&mut answers, ended),
    };
    show(&mut answers, &mut screen, settled)?;
    for line in commands.lines() {
        match parse(&line?) {
            Ok(Line::Quit) => break,
            Ok(Line::Tree) => show(&mut answers, &mut screen, true)?,
            Ok(Line::Read(selector)) => {
                match value(&screen.scene(), &selector) {
                    Ok(found) => {
                        answers.write_all(&found)?;
                        writeln!(answers, "\n.")?;
                    }
                    Err(message) => writeln!(answers, "error: {message}\n.")?,
                }
                answers.flush()?;
            }
            Ok(Line::Act(action)) => match perform(screen, &action) {
                Done::Moved(next, settled) => {
                    screen = next;
                    show(&mut answers, &mut screen, settled)?;
                }
                Done::Refused(kept, message) => {
                    screen = kept;
                    writeln!(answers, "error: {message}\n.")?;
                    answers.flush()?;
                }
                Done::Ended(ended) => return report::<S>(&mut answers, ended),
            },
            Err(message) => {
                writeln!(answers, "error: {message}\n.")?;
                answers.flush()?;
            }
        }
    }
    screen.close();
    Ok(None)
}

/// 画面の木を一つ書く。
fn show(answers: &mut impl Write, screen: &mut impl Screen, settled: bool) -> std::io::Result<()> {
    if !settled {
        writeln!(answers, "busy")?;
    }
    write!(answers, "{}", screen.scene())?;
    writeln!(answers, ".")?;
    answers.flush()
}

/// 終わった実行を書いて返す。
fn report<S: Screen>(answers: &mut impl Write, ended: Box<S::Ended>) -> std::io::Result<Option<Box<S::Ended>>> {
    writeln!(answers, "{}\n.", S::ending(&ended))?;
    answers.flush()?;
    Ok(Some(ended))
}

#[cfg(test)]
mod tests;
