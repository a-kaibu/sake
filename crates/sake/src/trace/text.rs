//! 記録のテキストの形。
//!
//! ```text
//! sake-trace 4
//! runtime <ランタイムの revision>
//! image <実行ファイルの SHA-256>
//! executor <実行器の識別>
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
//! | change | `change <道筋> <mkdir\|rmdir\|rmfile> ok`、`change … err <失敗>` |
//! | list | `list <道筋> ok <数> <名前> <file <長さ>\|dir>…`、`list <道筋> err <失敗>` |
//! | close | `close <ファイル>` |
//! | submit | `submit <要求> <番号> <時刻> read <ファイル> <位置> <長さ>`、`… write <ファイル> <位置> <内容>` |
//! | cancel | `cancel <要求> <時刻>` |
//! | poll | `poll <時刻> none`、`poll <時刻> <要求> <番号> done <量> <内容>`、`… failed <番号> <量> <内容>`、`… cancelled <量> <内容>` |
//! | next-ready | `next-ready none`、`next-ready pending`、`next-ready <時刻>` |
//! | await | `await none`、`await <時刻>` |
//! | now・sleep | `now <時刻>`、`sleep <時刻>` |
//! | wall | `wall <1601 年からの 100 ナノ秒> <UTC から地方時を引いた分>` |
//! | ran | `ran <命令の数>` |
//! | write | `write <out\|err> <内容> ok`、`write … err <失敗>` |
//! | input | `input <時刻> none`、`input <時刻> <入力>` |
//! | next-input | `next-input none`、`next-input <時刻>` |
//!
//! 画面と音の行は [`outputs`] が定める。
//!
//! 入力は `move <横> <縦>`、`button <left\|right\|middle> <down\|up>`、`wheel <量>`、
//! `key <仮想キー> <走査コード> <-\|e> <down\|up>`、`text <UTF-16 の単位> <down\|up>`、`focus <in\|out>`、
//! `ime start`、`ime compose <UTF-8>`、`ime commit <UTF-8>`、`ime end` と書く。
//!
//! 道筋は名前ごとに 16 進で書いて `/` でつなぐ。名前の無い道筋は `.` と書く。

mod listing;
mod outputs;


use kome::{HostError, Instant, IoOutcome};

use super::{Event, FORMAT, Header, IoKey, Polled, ReplayError, TicketKey, Trace};
use crate::host::{Button, Change, Create, WallClock, FileToken, HostPath, Ime, InputEvent, OpenHow, Opened, Ready, Relocate, Relocation, Scan, StorageError, Stream, Transfer, Vk};
use crate::run::{CodePage, Speakers};
use crate::text::Wtf8;

/// 記録をテキストにする。
///
/// # 契約
/// - 後: 形式の行、見出し (runtime, image, executor, step-limit, limits, speakers, codepage)、やり取り一つに一行、end、steps の順のテキスト。`parse` で読むと同じ記録に戻る @test(any_recorded_run_replays_the_same)
#[must_use]
pub fn write(trace: &Trace) -> String {
    let mut out = String::new();
    let header = &trace.header;
    out.push_str(&format!("{FORMAT}\n"));
    out.push_str(&format!("runtime {}\n", header.runtime));
    out.push_str(&format!("image {}\n", hex(&header.image)));
    out.push_str(&format!("executor {}\n", header.executor));
    out.push_str(&format!("step-limit {}\n", header.step_limit));
    out.push_str(&format!("limits {}\n", header.limits));
    out.push_str(&format!("speakers {}\n", header.speakers.name()));
    out.push_str(&format!("codepage {}\n", header.code_page.name()));
    for event in &trace.events {
        out.push_str(&line(event));
        out.push('\n');
    }
    out.push_str(&format!("end {}\n", trace.end));
    out.push_str(&format!("steps {}\n", trace.steps));
    out
}

/// # 契約
/// - 後: 空なら `-`、そうでなければバイトごとに小文字 2 桁の 16 進を並べた語
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8]) -> String)]
fn hex(bytes: &[u8]) -> String {
    if bytes.is_empty() {
        return "-".to_owned();
    }
    bytes.iter().fold(String::new(), |mut out, byte| {
        out.push_str(&format!("{byte:02x}"));
        out
    })
}

/// # 契約
/// - 後: `slot.generation.issuer` の語
fn io(key: IoKey) -> String {
    format!("{}.{}.{}", key.slot, key.generation, key.issuer)
}

/// # 契約
/// - 後: 失敗ごとに異なる名前 (not-found, path-not-found, access-denied, is-directory, already-exists, not-empty, not-directory, failed)
const fn error(error: StorageError) -> &'static str {
    match error {
        StorageError::NotFound => "not-found",
        StorageError::PathNotFound => "path-not-found",
        StorageError::AccessDenied => "access-denied",
        StorageError::IsDirectory => "is-directory",
        StorageError::AlreadyExists => "already-exists",
        StorageError::NotEmpty => "not-empty",
        StorageError::NotDirectory => "not-directory",
        StorageError::Failed => "failed",
    }
}

/// # 契約
/// - 後: 部分が無ければ `.`、そうでなければ部分ごとの WTF-8 の 16 進を `/` でつないだ語
fn path(path: &HostPath) -> String {
    if path.parts().is_empty() {
        return ".".to_owned();
    }
    path.parts().iter().map(|part| hex(part.as_bytes())).collect::<Vec<_>>().join("/")
}

/// # 契約
/// - 後: 変更ごとに異なる名前 (mkdir, rmdir, rmfile)
const fn change(change: Change) -> &'static str {
    match change {
        Change::CreateDirectory => "mkdir",
        Change::RemoveDirectory => "rmdir",
        Change::RemoveFile => "rmfile",
    }
}

/// # 契約
/// - 後: 移すか写すかの名前 (move, copy) と、置き換えるかの名前 (replace, keep)
const fn relocation(how: Relocation) -> (&'static str, &'static str) {
    let kind = match how.how {
        Relocate::Move => "move",
        Relocate::Copy => "copy",
    };
    (kind, if how.replace { "replace" } else { "keep" })
}

/// # 契約
/// - 後: 読む・書く・切り詰めるの印 (r/w/t、無ければ -) 3 文字と作り方の名前
fn how(how: OpenHow) -> String {
    let flag = |on: bool, name: char| if on { name } else { '-' };
    let create = match how.create {
        Create::Never => "never",
        Create::IfMissing => "if-missing",
        Create::New => "new",
    };
    format!("{}{}{} {create}", flag(how.read, 'r'), flag(how.write, 'w'), flag(how.truncate, 't'))
}

/// # 契約
/// - 後: 結果の名前 (done, failed と失敗の番号, cancelled) と転送した量
fn outcome(outcome: IoOutcome) -> String {
    match outcome {
        IoOutcome::Done { transferred } => format!("done {transferred}"),
        IoOutcome::Failed { error, transferred } => format!("failed {} {transferred}", error.get()),
        IoOutcome::Cancelled { transferred } => format!("cancelled {transferred}"),
    }
}

/// # 契約
/// - 後: 押していれば `down`、離していれば `up`
const fn press(down: bool) -> &'static str {
    if down { "down" } else { "up" }
}

/// # 契約
/// - 後: ボタンの名前 (left, right, middle)
const fn button(button: Button) -> &'static str {
    match button {
        Button::Left => "left",
        Button::Right => "right",
        Button::Middle => "middle",
    }
}

/// # 契約
/// - 後: 入力の種類の名前と、その中身を空白で区切った語の列 (IME の文字列は 16 進)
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
///
/// # 契約
/// - 後: やり取りの種類の名前と中身を空白で区切った一行。`event` で読むと同じやり取りに戻る @test(any_text_is_read_or_refused)
#[must_use]
pub fn line(event: &Event) -> String {
    match event {
        Event::Begin { instance } => format!("begin {instance}"),
        Event::Halted => "halted".to_owned(),
        Event::Open { path: p, how: h, result: Ok(opened) } => {
            format!("open {} {} ok {} {} {}", path(p), how(*h), opened.file.0, u8::from(opened.existed), opened.len)
        }
        Event::Open { path: p, how: h, result: Err(e) } => format!("open {} {} err {}", path(p), how(*h), error(*e)),
        Event::Change { path: p, change: c, result } => match result {
            Ok(()) => format!("change {} {} ok", path(p), change(*c)),
            Err(e) => format!("change {} {} err {}", path(p), change(*c), error(*e)),
        },
        Event::Relocate { from, to, how, result } => {
            let (kind, replace) = relocation(*how);
            match result {
                Ok(len) => format!("relocate {} {} {kind} {replace} ok {len}", path(from), path(to)),
                Err(e) => format!("relocate {} {} {kind} {replace} err {}", path(from), path(to), error(*e)),
            }
        }
        Event::List { path: p, result } => listing::line(&path(p), result),
        Event::Close { file } => format!("close {}", file.0),
        Event::Submit { ticket, transfer: Transfer::Read { file, offset, len }, now } => {
            format!("submit {} {} {} read {} {offset} {len}", io(ticket.io), ticket.part, now.nanos(), file.0)
        }
        Event::Submit { ticket, transfer: Transfer::Write { file, offset, data }, now } => {
            format!("submit {} {} {} write {} {offset} {}", io(ticket.io), ticket.part, now.nanos(), file.0, hex(data.bytes()))
        }
        Event::Submit { ticket, transfer: Transfer::Resize { file, len }, now } => {
            format!("submit {} {} {} resize {} {len}", io(ticket.io), ticket.part, now.nanos(), file.0)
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
        Event::NextReady { ready: Ready::Idle } => "next-ready none".to_owned(),
        Event::NextReady { ready: Ready::Pending } => "next-ready pending".to_owned(),
        Event::NextReady { ready: Ready::At(at) } => format!("next-ready {}", at.nanos()),
        Event::Await { until: None } => "await none".to_owned(),
        Event::Await { until: Some(at) } => format!("await {}", at.nanos()),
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
        Event::Frame(key) => outputs::frame(key),
        Event::Sound(key) => outputs::sound(key),
    }
}

/// 一行の語を順に読む。
struct Words<'a> {
    words: core::str::Split<'a, char>,
    line: usize,
}

impl<'a> Words<'a> {
    /// # 契約
    /// - 後: この行の番号と `reason` の形の誤り
    const fn bad(&self, reason: &'static str) -> ReplayError {
        ReplayError::Format { line: self.line, reason }
    }

    /// # 契約
    /// - 拒む: 語が残っていなければ「語が足りない」
    /// - 後: 次の語を返し、一つ読み進める
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 読み尽くした区切りを終わりの状態にする
    fn word(&mut self) -> Result<&'a str, ReplayError> {
        self.words.next().ok_or_else(|| self.bad("語が足りない"))
    }

    /// # 契約
    /// - 拒む: 語が残っていれば「余分な語」
    /// - 後: 語が残っていない
    /// - 失敗: 何も変えない
    fn end(mut self) -> Result<(), ReplayError> {
        if self.words.next().is_some() { Err(self.bad("余分な語")) } else { Ok(()) }
    }

    /// # 契約
    /// - 拒む: 語が足りないか、64 ビットの符号無しの数でなければ誤り
    /// - 後: 次の語を数として読んで返す
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 数でない語も読み進めたまま
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u64, ReplayError>)]
    fn u64(&mut self) -> Result<u64, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("数でない"))
    }

    /// # 契約
    /// - 拒む: 語が足りないか、32 ビットの符号無しの数でなければ誤り
    /// - 後: 次の語を数として読んで返す
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 数でない語も読み進めたまま
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<u32, ReplayError>)]
    fn u32(&mut self) -> Result<u32, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("32 ビットの数でない"))
    }

    /// # 契約
    /// - 拒む: 語が足りないか、32 ビットの符号つきの数でなければ誤り
    /// - 後: 次の語を数として読んで返す
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 数でない語も読み進めたまま
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<i32, ReplayError>)]
    fn i32(&mut self) -> Result<i32, ReplayError> {
        let word = self.word()?;
        word.parse().map_err(|_| self.bad("32 ビットの符号つきの数でない"))
    }

    /// # 契約
    /// - 拒む: 語が足りないか、数でなければ誤り
    /// - 後: 次の語をナノ秒の時刻として読んで返す
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 数でない語も読み進めたまま
    fn instant(&mut self) -> Result<Instant, ReplayError> {
        self.u64().map(Instant::from_nanos)
    }

    /// # 契約
    /// - 拒む: 語が足りないか、`none` でも数でもなければ誤り
    /// - 後: `none` なら `None`、数ならナノ秒の時刻
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 数でない語も読み進めたまま
    fn maybe_instant(&mut self) -> Result<Option<Instant>, ReplayError> {
        match self.word()? {
            "none" => Ok(None),
            word => word.parse().map(|nanos| Some(Instant::from_nanos(nanos))).map_err(|_| self.bad("none でも時刻でもない")),
        }
    }

    /// # 契約
    /// - 拒む: 語が足りないか、`none`・`pending`・数のどれでもなければ誤り
    /// - 後: `none` なら要求が無い、`pending` なら時刻の分からない要求がある、数ならその時刻に終端する
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 知らない語も読み進めたまま
    fn ready(&mut self) -> Result<Ready, ReplayError> {
        match self.word()? {
            "none" => Ok(Ready::Idle),
            "pending" => Ok(Ready::Pending),
            word => word.parse().map(|nanos| Ready::At(Instant::from_nanos(nanos))).map_err(|_| self.bad("none でも pending でも時刻でもない")),
        }
    }

    /// # 契約
    /// - 拒む: 語が足りないか、`down` でも `up` でもなければ誤り
    /// - 後: `down` なら押した、`up` なら離した
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 知らない語も読み進めたまま
    fn press(&mut self) -> Result<bool, ReplayError> {
        match self.word()? {
            "down" => Ok(true),
            "up" => Ok(false),
            _ => Err(self.bad("down か up")),
        }
    }

    /// # 契約
    /// - 拒む: 16 進のバイト列でないか、UTF-8 でなければ誤り
    /// - 後: 16 進のバイト列を UTF-8 の文字列として返す
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 読めない語も読み進めたまま
    fn text(&mut self) -> Result<String, ReplayError> {
        let bytes = self.hex()?;
        String::from_utf8(bytes).map_err(|_| self.bad("UTF-8 でない"))
    }

    /// # 契約
    /// - 拒む: 知らない入力、知らないボタンや IME の出来事、形の違う中身は誤り
    /// - 後: `none` なら `None`、そうでなければ `input` の書いた語の列を読んだ入力
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 誤りの語までを読み進めたまま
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

    /// # 契約
    /// - 拒む: 語が足りないか、16 進のバイト列でなければ誤り
    /// - 後: `-` なら空、そうでなければ 2 桁ずつ読んだバイト列
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 読めない語も読み進めたまま
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<u8>, ReplayError>)]
    fn hex(&mut self) -> Result<Vec<u8>, ReplayError> {
        let word = self.word()?;
        unhex(word).ok_or_else(|| self.bad("16 進のバイト列でない"))
    }

    /// # 契約
    /// - 拒む: 語が足りないか、`.` で区切った三つの数でなければ誤り
    /// - 後: `io` の書いた語を読んだ要求の識別
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 読めない語も読み進めたまま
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

    /// # 契約
    /// - 拒む: 要求の識別か部分の番号が読めなければ誤り
    /// - 後: 要求の識別と部分の番号の組
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 誤りの語までを読み進めたまま
    fn ticket(&mut self) -> Result<TicketKey, ReplayError> {
        Ok(TicketKey { io: self.io()?, part: self.u32()? })
    }

    /// # 契約
    /// - 拒む: 語が足りないか、`error` の書く名前のどれでもなければ誤り
    /// - 後: その名前の失敗
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 知らない語も読み進めたまま
    fn error(&mut self) -> Result<StorageError, ReplayError> {
        let word = self.word()?;
        StorageError::ALL.into_iter().find(|candidate| error(*candidate) == word).ok_or_else(|| self.bad("知らない失敗"))
    }

    /// # 契約
    /// - 拒む: 語が足りないか、部分が 16 進の WTF-8 でなければ誤り
    /// - 後: `.` なら部分の無い道筋、そうでなければ `/` で区切った部分ごとの道筋
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 読めない語も読み進めたまま
    fn path(&mut self) -> Result<HostPath, ReplayError> {
        let word = self.word()?;
        if word == "." {
            return Ok(HostPath::new(Vec::new()));
        }
        let parts = word.split('/').map(|part| unhex(part).and_then(Wtf8::from_bytes)).collect::<Option<Vec<_>>>();
        parts.map(HostPath::new).ok_or_else(|| self.bad("道筋の形でない"))
    }

    /// # 契約
    /// - 拒む: 印が 3 文字の r/w/t か - でないか、知らない作り方なら誤り
    /// - 後: `how` の書いた二つの語を読んだ開き方
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 誤りの語までを読み進めたまま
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

    /// # 契約
    /// - 拒む: 知らない結果の名前か、数の読めない中身は誤り
    /// - 後: `outcome` の書いた語を読んだ結果
    /// - 変える: self.words
    /// - 失敗: 変えうる self.words — 誤りの語までを読み進めたまま
    fn outcome(&mut self) -> Result<IoOutcome, ReplayError> {
        match self.word()? {
            "done" => Ok(IoOutcome::Done { transferred: self.u64()? }),
            "failed" => Ok(IoOutcome::Failed { error: HostError::new(self.u32()?), transferred: self.u64()? }),
            "cancelled" => Ok(IoOutcome::Cancelled { transferred: self.u64()? }),
            _ => Err(self.bad("知らない結果")),
        }
    }
}

/// # 契約
/// - 拒む: 空、奇数の長さ、16 進でない文字なら `None`
/// - 後: `-` なら空、そうでなければ 2 桁ずつ読んだバイト列 (`hex` の逆)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&str) -> Option<Vec<u8>>)]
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
///
/// # 契約
/// - 拒む: 知らない種類、形の違う中身、余分な語は `line` 行目の `Format` @test(the_text_format_is_refused_line_by_line)
/// - 後: `line` の書いた行を読んだやり取り @test(any_text_is_read_or_refused)
/// - 失敗: 何も変えない @test(the_text_format_is_refused_line_by_line)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(&str, usize) -> Result<Event, ReplayError>)]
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
        "change" => {
            let path = words.path()?;
            let change = match words.word()? {
                "mkdir" => Change::CreateDirectory,
                "rmdir" => Change::RemoveDirectory,
                "rmfile" => Change::RemoveFile,
                _ => return Err(words.bad("mkdir か rmdir か rmfile")),
            };
            let result = match words.word()? {
                "ok" => Ok(()),
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Change { path, change, result }
        }
        "relocate" => {
            let from = words.path()?;
            let to = words.path()?;
            let how = match words.word()? {
                "move" => Relocate::Move,
                "copy" => Relocate::Copy,
                _ => return Err(words.bad("move か copy")),
            };
            let replace = match words.word()? {
                "replace" => true,
                "keep" => false,
                _ => return Err(words.bad("replace か keep")),
            };
            let result = match words.word()? {
                "ok" => Ok(words.u64()?),
                "err" => Err(words.error()?),
                _ => return Err(words.bad("ok か err")),
            };
            Event::Relocate { from, to, how: Relocation { how, replace }, result }
        }
        "list" => listing::read(&mut words)?,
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
                "write" => Transfer::Write { file, offset, data: crate::host::Payload::new(words.hex()?) },
                // 長さを変える要求は位置の欄に新しい長さを書く。
                "resize" => Transfer::Resize { file, len: offset },
                _ => return Err(words.bad("read か write か resize")),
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
        "next-ready" => Event::NextReady { ready: words.ready()? },
        "await" => Event::Await { until: words.maybe_instant()? },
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
        "frame" => Event::Frame(outputs::read_frame(&mut words)?),
        "sound" => Event::Sound(outputs::read_sound(&mut words)?),
        _ => return Err(words.bad("知らないやり取り")),
    };
    words.end()?;
    Ok(event)
}

/// `key` で始まる行の残り。
///
/// # 契約
/// - 拒む: 行が無ければ「途中で終わっている」、`key` と空白で始まらなければ「決まった順の見出しでない」
/// - 後: 次の行の番号 (1 から) と `key` と空白を除いた残りを返し、一行読み進める
/// - 変える: lines
/// - 失敗: 変えうる lines — 合わない行も読み進めたまま
///
/// 篩型で絞らない: 整数はどの値でも (行を読み進めるだけ)
#[flux_rs::spec(fn<I>(&mut I, &str) -> Result<(usize, &str), ReplayError>)]
fn field<'a, I: Iterator<Item = (usize, &'a str)>>(lines: &mut I, key: &str) -> Result<(usize, &'a str), ReplayError> {
    let (at, text) = lines.next().ok_or(ReplayError::Format { line: 0, reason: "記録が途中で終わっている" })?;
    let line = at.saturating_add(1);
    let rest = text.strip_prefix(key).and_then(|rest| rest.strip_prefix(' '));
    rest.map(|rest| (line, rest)).ok_or(ReplayError::Format { line, reason: "決まった順の見出しでない" })
}

/// テキストから記録を読む。
///
/// # 契約
/// - 拒む: 形式の行が違えば `Version`、見出し (runtime, image, executor, step-limit, limits, speakers, codepage) の順や形、やり取りの行、end と steps の行が違うか後に行があれば `Format` @test(the_text_format_is_refused_line_by_line)
/// - 後: `write` の書いたテキストを読んだ記録 @test(any_recorded_run_replays_the_same)
/// - 失敗: 何も変えない @test(the_text_format_is_refused_line_by_line)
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
    let executor = field(&mut lines, "executor")?.1.to_owned();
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
    Ok(Trace { header: Header { runtime, image, executor, step_limit, limits, speakers, code_page }, events, end, steps })
}
