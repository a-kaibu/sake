//! 記録のテキストの形。
//!
//! ```text
//! sake-trace 2
//! runtime <ランタイムの revision>
//! image <実行ファイルの SHA-256>
//! step-limit <命令の数の上限>
//! limits <kome の資源の上限>
//! speakers <virtual|none>
//! codepage <932|1252>
//! <やり取り>...
//! end <終わり方>
//! steps <実行した命令の数>
//! ```
//!
//! やり取りは 1 行に一つで、空白で区切った語の列である。バイト列と名前は 16 進で書き、空なら
//! `-` と書く。時刻はナノ秒、I/O 要求は `スロット.世代.発行元` と書く。
//!
//! | やり取り | 形 |
//! | --- | --- |
//! | begin | `begin <実行の識別>` |
//! | halted | `halted` |
//! | open | `open <道筋> <rwt> <never\|if-missing\|new> ok <ファイル> <0\|1>`、`open … err <失敗>` |
//! | close | `close <ファイル>` |
//! | submit | `submit <要求> <番号> <時刻> read <ファイル> <位置> <長さ>`、`… write <ファイル> <位置> <内容>` |
//! | cancel | `cancel <要求> <時刻>` |
//! | poll | `poll <時刻> none`、`poll <時刻> <要求> <番号> done <量> <内容>`、`… failed <番号> <量> <内容>`、`… cancelled <量> <内容>` |
//! | next-ready | `next-ready none`、`next-ready <時刻>` |
//! | now・sleep | `now <時刻>`、`sleep <時刻>` |
//! | wall | `wall <1601 年からの 100 ナノ秒> <UTC から地方時を引いた分>` |
//! | ran | `ran <命令の数>` |
//! | write | `write <out\|err> <内容> ok`、`write … err <失敗>` |
//! | input | `input <時刻> none`、`input <時刻> <入力>` |
//! | next-input | `next-input none`、`next-input <時刻>` |
//!
//! 入力は `move <横> <縦>`、`button <left\|right\|middle> <down\|up>`、`wheel <量>`、
//! `key <仮想キー> <走査コード> <-\|e> <down\|up>`、`text <UTF-16 の単位> <down\|up>`、`focus <in\|out>`、
//! `ime start`、`ime compose <UTF-8>`、`ime commit <UTF-8>`、`ime end` と書く。
//!
//! 道筋は名前ごとに 16 進で書いて `/` でつなぐ。名前の無い道筋は `.` と書く。

use core::fmt::Write as _;

use kome::{HostError, Instant, IoOutcome};

use super::{Event, FORMAT, Header, IoKey, Polled, ReplayError, TicketKey, Trace};
use crate::host::{Button, Create, WallClock, FileToken, HostPath, Ime, InputEvent, OpenHow, Opened, Scan, StorageError, Stream, Transfer, Vk};
use crate::run::{CodePage, Speakers};

/// 記録をテキストにする。
#[must_use]
pub fn write(trace: &Trace) -> String {
    let mut out = String::new();
    let header = &trace.header;
    let _ = writeln!(out, "{FORMAT}");
    let _ = writeln!(out, "runtime {}", header.runtime);
    let _ = writeln!(out, "image {}", hex(&header.image));
    let _ = writeln!(out, "step-limit {}", header.step_limit);
    let _ = writeln!(out, "limits {}", header.limits);
    let _ = writeln!(out, "speakers {}", header.speakers.name());
    let _ = writeln!(out, "codepage {}", header.code_page.name());
    for event in &trace.events {
        out.push_str(&line(event));
        out.push('\n');
    }
    let _ = writeln!(out, "end {}", trace.end);
    let _ = writeln!(out, "steps {}", trace.steps);
    out
}

fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    bytes.iter().fold(String::new(), |mut out, byte| {
        let _ = write!(out, "{byte:02x}");
        out
    })
}

fn io(key: IoKey) -> String {
    format!("{}.{}.{}", key.slot, key.generation, key.issuer)
}

fn error(error: StorageError) -> &'static str {
    match error {
        StorageError::NotFound => "not-found",
        StorageError::PathNotFound => "path-not-found",
        StorageError::AccessDenied => "access-denied",
        StorageError::IsDirectory => "is-directory",
        StorageError::AlreadyExists => "already-exists",
        StorageError::Failed => "failed",
    }
}

fn path(path: &HostPath) -> String {
    if path.parts().is_empty() {
        return ".".to_owned();
    }
    path.parts().iter().map(|part| hex(part.as_bytes())).collect::<Vec<_>>().join("/")
}

fn how(how: OpenHow) -> String {
    let flag = |on: bool, name: char| if on { name } else { '-' };
    let create = match how.create {
        Create::Never => "never",
        Create::IfMissing => "if-missing",
        Create::New => "new",
    };
    format!("{}{}{} {create}", flag(how.read, 'r'), flag(how.write, 'w'), flag(how.truncate, 't'))
}

fn outcome(outcome: IoOutcome) -> String {
    match outcome {
        IoOutcome::Done { transferred } => format!("done {transferred}"),
        IoOutcome::Failed { error, transferred } => format!("failed {} {transferred}", error.get()),
        IoOutcome::Cancelled { transferred } => format!("cancelled {transferred}"),
    }
}

const fn press(down: bool) -> &'static str {
    if down { "down" } else { "up" }
}

const fn button(button: Button) -> &'static str {
    match button {
        Button::Left => "left",
        Button::Right => "right",
        Button::Middle => "middle",
    }
}

fn input(event: &InputEvent) -> String {
    match event {
        InputEvent::Move { x, y } => format!("move {x} {y}"),
        InputEvent::Button { button: b, down } => format!("button {} {}", button(*b), press(*down)),
        InputEvent::Wheel { delta } => format!("wheel {delta}"),
        InputEvent::Key { vk, scan, down } => format!("key {} {} {} {}", vk.0, scan.code, if scan.extended { "e" } else { "-" }, press(*down)),
        InputEvent::Text { unit, down } => format!("text {unit} {}", press(*down)),
        InputEvent::Focus { focused } => format!("focus {}", if *focused { "in" } else { "out" }),
        InputEvent::Ime(Ime::Start) => "ime start".to_owned(),
        InputEvent::Ime(Ime::Compose { text }) => format!("ime compose {}", hex(text.as_bytes())),
        InputEvent::Ime(Ime::Commit { text }) => format!("ime commit {}", hex(text.as_bytes())),
        InputEvent::Ime(Ime::End) => "ime end".to_owned(),
    }
}

/// やり取り一つの行。
#[must_use]
pub fn line(event: &Event) -> String {
    match event {
        Event::Begin { instance } => format!("begin {instance}"),
        Event::Halted => "halted".to_owned(),
        Event::Open { path: p, how: h, result: Ok(opened) } => {
            format!("open {} {} ok {} {} {}", path(p), how(*h), opened.file.0, u8::from(opened.existed), opened.len)
        }
        Event::Open { path: p, how: h, result: Err(e) } => format!("open {} {} err {}", path(p), how(*h), error(*e)),
        Event::Close { file } => format!("close {}", file.0),
        Event::Submit { ticket, transfer: Transfer::Read { file, offset, len }, now } => {
            format!("submit {} {} {} read {} {offset} {len}", io(ticket.io), ticket.part, now.nanos(), file.0)
        }
        Event::Submit { ticket, transfer: Transfer::Write { file, offset, data }, now } => {
            format!("submit {} {} {} write {} {offset} {}", io(ticket.io), ticket.part, now.nanos(), file.0, hex(data))
        }
        Event::Cancel { io: key, now } => format!("cancel {} {}", io(*key), now.nanos()),
        Event::Poll { now, finished: None } => format!("poll {} none", now.nanos()),
        Event::Poll { now, finished: Some(polled) } => format!(
            "poll {} {} {} {} {}",
            now.nanos(),
            io(polled.ticket.io),
            polled.ticket.part,
            outcome(polled.outcome),
            hex(&polled.data)
        ),
        Event::NextReady { at: None } => "next-ready none".to_owned(),
        Event::NextReady { at: Some(at) } => format!("next-ready {}", at.nanos()),
        Event::Now { at } => format!("now {}", at.nanos()),
        Event::Wall { at } => format!("wall {} {}", at.utc, at.bias),
        Event::Sleep { at } => format!("sleep {}", at.nanos()),
        Event::Ran { steps } => format!("ran {steps}"),
        Event::Input { now, event: None } => format!("input {} none", now.nanos()),
        Event::Input { now, event: Some(event) } => format!("input {} {}", now.nanos(), input(event)),
        Event::NextInput { at: None } => "next-input none".to_owned(),
        Event::NextInput { at: Some(at) } => format!("next-input {}", at.nanos()),
        Event::Write { stream, bytes, result } => {
            let stream = match stream {
                Stream::Out => "out",
                Stream::Err => "err",
            };
            match result {
                Ok(()) => format!("write {stream} {} ok", hex(bytes)),
                Err(e) => format!("write {stream} {} err {}", hex(bytes), error(*e)),
            }
        }
    }
}

/// 一行の語を順に読む。
struct Words<'a> {
    words: core::str::Split<'a, char>,
    line: usize,
}

impl<'a> Words<'a> {
    const fn bad(&self, reason: &'static str) -> ReplayError {
        ReplayError::Format { line: self.line, reason }
    }

    fn word(&mut self) -> Result<&'a str, ReplayError> {
        self.words.next().ok_or_else(|| self.bad("語が足りない"))
    }

    fn end(mut self) -> Result<(), ReplayError> {
        if self.words.next().is_some() { Err(self.bad("余分な語")) } else { Ok(()) }
    }

    fn u64(&mut self) -> Result<u64, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("数でない"))
    }

    fn u32(&mut self) -> Result<u32, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("32 ビットの数でない"))
    }

    fn i32(&mut self) -> Result<i32, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("32 ビットの符号つきの数でない"))
    }

    fn instant(&mut self) -> Result<Instant, ReplayError> {
        self.u64().map(Instant::from_nanos)
    }

    fn press(&mut self) -> Result<bool, ReplayError> {
        match self.word()? {
            "down" => Ok(true),
            "up" => Ok(false),
            _ => Err(self.bad("down か up")),
        }
    }

    fn text(&mut self) -> Result<String, ReplayError> {
        let bytes = self.hex()?;
        String::from_utf8(bytes).map_err(|_| self.bad("UTF-8 でない"))
    }

    fn input(&mut self) -> Result<Option<InputEvent>, ReplayError> {
        let event = match self.word()? {
            "none" => return Ok(None),
            "move" => {
                let x = self.word()?.parse().map_err(|_| self.bad("座標でない"))?;
                let y = self.word()?.parse().map_err(|_| self.bad("座標でない"))?;
                InputEvent::Move { x, y }
            }
            "button" => {
                let button = match self.word()? {
                    "left" => Button::Left,
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => return Err(self.bad("知らないボタン")),
                };
                InputEvent::Button { button, down: self.press()? }
            }
            "wheel" => InputEvent::Wheel { delta: self.word()?.parse().map_err(|_| self.bad("ホイールの量でない"))? },
            "key" => {
                let vk = Vk(self.word()?.parse().map_err(|_| self.bad("仮想キーでない"))?);
                let code = self.word()?.parse().map_err(|_| self.bad("走査コードでない"))?;
                let extended = match self.word()? {
                    "e" => true,
                    "-" => false,
                    _ => return Err(self.bad("e か -")),
                };
                InputEvent::Key { vk, scan: Scan { code, extended }, down: self.press()? }
            }
            "text" => {
                let unit = self.word()?.parse().map_err(|_| self.bad("UTF-16 の単位でない"))?;
                InputEvent::Text { unit, down: self.press()? }
            }
            "focus" => match self.word()? {
                "in" => InputEvent::Focus { focused: true },
                "out" => InputEvent::Focus { focused: false },
                _ => return Err(self.bad("in か out")),
            },
            "ime" => InputEvent::Ime(match self.word()? {
                "start" => Ime::Start,
                "compose" => Ime::Compose { text: self.text()? },
                "commit" => Ime::Commit { text: self.text()? },
                "end" => Ime::End,
                _ => return Err(self.bad("知らない IME の出来事")),
            }),
            _ => return Err(self.bad("知らない入力")),
        };
        Ok(Some(event))
    }

    fn hex(&mut self) -> Result<Vec<u8>, ReplayError> {
        let word = self.word()?;
        unhex(word).ok_or_else(|| self.bad("16 進のバイト列でない"))
    }

    fn io(&mut self) -> Result<IoKey, ReplayError> {
        let word = self.word()?;
        let mut parts = word.split('.');
        match (parts.next(), parts.next(), parts.next(), parts.next()) {
            (Some(slot), Some(generation), Some(issuer), None) => match (slot.parse(), generation.parse(), issuer.parse()) {
                (Ok(slot), Ok(generation), Ok(issuer)) => Ok(IoKey { slot, generation, issuer }),
                _ => Err(self.bad("I/O 要求の番号でない")),
            },
            _ => Err(self.bad("I/O 要求の形でない")),
        }
    }

    fn ticket(&mut self) -> Result<TicketKey, ReplayError> {
        Ok(TicketKey { io: self.io()?, part: self.u32()? })
    }

    fn error(&mut self) -> Result<StorageError, ReplayError> {
        let word = self.word()?;
        StorageError::ALL.into_iter().find(|candidate| error(*candidate) == word).ok_or_else(|| self.bad("知らない失敗"))
    }

    fn path(&mut self) -> Result<HostPath, ReplayError> {
        let word = self.word()?;
        if word == "." {
            return Ok(HostPath::new(Vec::new()));
        }
        let parts = word.split('/').map(|part| unhex(part).and_then(|bytes| String::from_utf8(bytes).ok())).collect::<Option<Vec<_>>>();
        parts.map(HostPath::new).ok_or_else(|| self.bad("道筋の形でない"))
    }

    fn how(&mut self) -> Result<OpenHow, ReplayError> {
        let flags = self.word()?.as_bytes();
        let create = match self.word()? {
            "never" => Create::Never,
            "if-missing" => Create::IfMissing,
            "new" => Create::New,
            _ => return Err(self.bad("知らない作り方")),
        };
        let flag = |at: usize, name: u8| match flags.get(at) {
            Some(&byte) if byte == name => Some(true),
            Some(b'-') => Some(false),
            Some(_) | None => None,
        };
        match (flag(0, b'r'), flag(1, b'w'), flag(2, b't'), flags.len()) {
            (Some(read), Some(write), Some(truncate), 3) => Ok(OpenHow { read, write, create, truncate }),
            _ => Err(self.bad("開き方の形でない")),
        }
    }

    fn outcome(&mut self) -> Result<IoOutcome, ReplayError> {
        match self.word()? {
            "done" => Ok(IoOutcome::Done { transferred: self.u64()? }),
            "failed" => Ok(IoOutcome::Failed { error: HostError::new(self.u32()?), transferred: self.u64()? }),
            "cancelled" => Ok(IoOutcome::Cancelled { transferred: self.u64()? }),
            _ => Err(self.bad("知らない結果")),
        }
    }
}

fn unhex(word: &str) -> Option<Vec<u8>> {
    if word == "-" {
        return Some(Vec::new());
    }
    if word.is_empty() || !word.len().is_multiple_of(2) {
        return None;
    }
    word.as_bytes()
        .chunks(2)
        .map(|pair| core::str::from_utf8(pair).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok()))
        .collect()
}

/// やり取り一つの行を読む。`line` は行の番号。
pub fn event(text: &str, line: usize) -> Result<Event, ReplayError> {
    let mut words = Words { words: text.split(' '), line };
    let event = match words.word()? {
        "open" => {
            let path = words.path()?;
            let how = words.how()?;
            let result = match words.word()? {
                "ok" => {
                    let file = FileToken(words.u64()?);
                    let existed = match words.word()? {
                        "0" => false,
                        "1" => true,
                        _ => return Err(words.bad("在ったかは 0 か 1")),
                    };
                    Ok(Opened { file, existed, len: words.u64()? })
                }
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Open { path, how, result }
        }
        "begin" => Event::Begin { instance: words.u64()? },
        "halted" => Event::Halted,
        "close" => Event::Close { file: FileToken(words.u64()?) },
        "submit" => {
            let ticket = words.ticket()?;
            let now = words.instant()?;
            let kind = words.word()?;
            let file = FileToken(words.u64()?);
            let offset = words.u64()?;
            let transfer = match kind {
                "read" => Transfer::Read { file, offset, len: words.u32()? },
                "write" => Transfer::Write { file, offset, data: words.hex()? },
                _ => return Err(words.bad("read か write")),
            };
            Event::Submit { ticket, transfer, now }
        }
        "cancel" => Event::Cancel { io: words.io()?, now: words.instant()? },
        "poll" => {
            let now = words.instant()?;
            let mut peek = Words { words: words.words.clone(), line };
            if peek.word()? == "none" {
                words.word()?;
                Event::Poll { now, finished: None }
            } else {
                let ticket = words.ticket()?;
                let outcome = words.outcome()?;
                Event::Poll { now, finished: Some(Polled { ticket, outcome, data: words.hex()? }) }
            }
        }
        "next-ready" => {
            let mut peek = Words { words: words.words.clone(), line };
            if peek.word()? == "none" {
                words.word()?;
                Event::NextReady { at: None }
            } else {
                Event::NextReady { at: Some(words.instant()?) }
            }
        }
        "input" => Event::Input { now: words.instant()?, event: words.input()? },
        "next-input" => {
            let mut peek = Words { words: words.words.clone(), line };
            if peek.word()? == "none" {
                words.word()?;
                Event::NextInput { at: None }
            } else {
                Event::NextInput { at: Some(words.instant()?) }
            }
        }
        "now" => Event::Now { at: words.instant()? },
        "wall" => Event::Wall { at: WallClock { utc: words.u64()?, bias: words.i32()? } },
        "sleep" => Event::Sleep { at: words.instant()? },
        "ran" => Event::Ran { steps: words.u64()? },
        "write" => {
            let stream = match words.word()? {
                "out" => Stream::Out,
                "err" => Stream::Err,
                _ => return Err(words.bad("out か err")),
            };
            let bytes = words.hex()?;
            let result = match words.word()? {
                "ok" => Ok(()),
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Write { stream, bytes, result }
        }
        _ => return Err(words.bad("知らないやり取り")),
    };
    words.end()?;
    Ok(event)
}

/// `key` で始まる行の残り。
fn field<'a>(lines: &mut impl Iterator<Item = (usize, &'a str)>, key: &str) -> Result<(usize, &'a str), ReplayError> {
    let (at, text) = lines.next().ok_or(ReplayError::Format { line: 0, reason: "記録が途中で終わっている" })?;
    let line = at.saturating_add(1);
    let rest = text.strip_prefix(key).and_then(|rest| rest.strip_prefix(' '));
    rest.map(|rest| (line, rest)).ok_or(ReplayError::Format { line, reason: "決まった順の見出しでない" })
}

/// テキストから記録を読む。
pub fn parse(text: &str) -> Result<Trace, ReplayError> {
    let mut lines = text.lines().enumerate();
    match lines.next() {
        Some((_, first)) if first == FORMAT => {}
        Some((_, first)) => return Err(ReplayError::Version(first.to_owned())),
        None => return Err(ReplayError::Format { line: 1, reason: "空の記録" }),
    }
    let runtime = field(&mut lines, "runtime")?.1.to_owned();
    let (line, image) = field(&mut lines, "image")?;
    let image = unhex(image).and_then(|image| <[u8; 32]>::try_from(image).ok()).ok_or(ReplayError::Format { line, reason: "SHA-256 の形でない" })?;
    let (line, step_limit) = field(&mut lines, "step-limit")?;
    let step_limit = step_limit.parse().map_err(|_| ReplayError::Format { line, reason: "数でない" })?;
    let limits = field(&mut lines, "limits")?.1.to_owned();
    let (line, speakers) = field(&mut lines, "speakers")?;
    let speakers = Speakers::from_name(speakers).ok_or(ReplayError::Format { line, reason: "音の出力装置の名前でない" })?;
    let (line, code_page) = field(&mut lines, "codepage")?;
    let code_page = CodePage::from_name(code_page).ok_or(ReplayError::Format { line, reason: "コードページの番号でない" })?;
    let mut events = Vec::new();
    let end = loop {
        let (at, text) = lines.next().ok_or(ReplayError::Format { line: 0, reason: "終わり方の行が無い" })?;
        match text.strip_prefix("end ") {
            Some(end) => break end.to_owned(),
            None => events.push(event(text, at.saturating_add(1))?),
        }
    };
    let (line, steps) = field(&mut lines, "steps")?;
    let steps = steps.parse().map_err(|_| ReplayError::Format { line, reason: "数でない" })?;
    if let Some((at, _)) = lines.next() {
        return Err(ReplayError::Format { line: at.saturating_add(1), reason: "命令の数の後に行がある" });
    }
    Ok(Trace { header: Header { runtime, image, step_limit, limits, speakers, code_page }, events, end, steps })
}
