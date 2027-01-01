//! MCI の命令の入口 (`mciSendCommandA`・`W`、`mciSendStringA`・`W`)。規則は Windows 実機 (guest/mciwave.golden・mcistring.golden ほか)。
//!
//! ゲストの文字列を読む・ファイルを読む・待つ・ホストとウィンドウに触れることは頼み ([`MciAsk`]) にして、続きは保存できる値 ([`Next`]) に書く。

use kome::{Instant, ThreadId};
use sake_core::end::Broken;
use sake_kernel32_core::codepage::CodePage;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::wait::Woken;

use crate::answer::{Buffer, Said};
use crate::code::Code;
use crate::command::refused;
use crate::effect::Effects;
use crate::mci::MciCase;
use crate::table::{self, Mci, Movies};
use crate::wave::decks::WaveDecks;
use crate::wave::decks::Waited;

mod ask;
mod command;
mod movie;
mod string;
mod wave;

#[cfg(test)]
mod tests;

pub use ask::{After, Located, MciAsk, MciReply, Next, OpenCall, Talk, Then};
pub use command::{SendCommandA, SendCommandW};
pub use string::{SendStringA, SendStringW};

/// 命令の借りる状態。
pub struct Desk<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 開いた WAVE の装置。
    pub waves: &'a mut WaveDecks,
    /// 動画の装置。
    pub movies: &'a mut Movies,
    /// プロセスの MCI の状態。
    pub mci: &'a mut Mci,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 今の時刻。
    pub now: Instant,
    /// 仮想の音の装置があるか。
    pub audible: bool,
    /// 音の出力装置が一つも無いか。
    pub no_output: bool,
    /// ANSI の関数の文字の符号。
    pub code_page: CodePage,
    /// x64 のプログラムか。
    pub wide: bool,
}

/// 一手。
type Move = Result<Step<MciAsk, Next>, Halt>;

/// 最後のエラーを 0 にして、命令の結果 `result` を答える。
const fn settled(result: Result<(), Code>) -> Answer {
    let word = match result {
        Ok(()) => 0,
        Err(code) => code.word(),
    };
    Answer::fail(WinError::SUCCESS, word)
}

impl Talk {
    const fn buffer(self) -> Buffer {
        Buffer { chars: self.chars, at: self.at, size: self.size }
    }

    /// 答えを空にする。
    fn clear(self, desk: &mut Desk<'_>) -> Result<(), Halt> {
        self.buffer().clear(&mut desk.guest, desk.code_page)
    }

    /// 命令の結果の答え。鳴らすために開いた装置なら最後のエラーを変えない。
    const fn settle(self, result: Result<(), Code>) -> Answer {
        if self.silent {
            let word = match result {
                Ok(()) => 0,
                Err(code) => code.word(),
            };
            Answer::new(word)
        } else {
            settled(result)
        }
    }

    /// 答えを空にして、命令の結果を答える。
    fn done(self, desk: &mut Desk<'_>, result: Result<(), Code>) -> Result<Answer, Halt> {
        self.clear(desk)?;
        Ok(self.settle(result))
    }

    /// 文字列 `said` を答える。
    fn answer(self, desk: &mut Desk<'_>, said: &Said) -> Result<Answer, Halt> {
        let result = self.buffer().answer(&mut desk.guest, desk.code_page, said)?;
        Ok(self.settle(result))
    }

    /// 答えを空にして、最後のエラーを変えずに誤り `code` を答える。
    fn reject(self, desk: &mut Desk<'_>, code: Code) -> Result<Answer, Halt> {
        self.clear(desk)?;
        Ok(Answer::new(code.word()))
    }
}

/// する事 `effects` を済ませてから `then` をする。
fn proceed(desk: &mut Desk<'_>, effects: Effects, then: Then) -> Move {
    if effects.0.is_empty() {
        finish(desk, then)
    } else {
        Ok(Step::Ask(MciAsk::Effects(effects), Next::Then(then)))
    }
}

/// する事の後の `then`。
fn finish(desk: &mut Desk<'_>, then: Then) -> Move {
    match then {
        Then::Answer(answer) => Ok(Step::Done(answer)),
        Then::Wait { id, then } => wave::wait(desk, id, then),
        Then::Show(target) => Ok(Step::Ask(MciAsk::Show(target), Next::Never)),
        Then::Close(stage) => Ok(Step::Ask(MciAsk::Close(stage), Next::Never)),
        Then::Aim(target) => Ok(Step::Ask(MciAsk::Aim(target), Next::Never)),
    }
}

/// 空いている最も小さい装置の番号。
fn lowest_free(desk: &Desk<'_>) -> Result<u32, Halt> {
    table::lowest_free(|id| desk.waves.open(id), desk.movies).ok_or(Halt::Broken(Broken::State("MCI の装置の番号が尽きた")))
}

/// 構造体の欄に値を書く。
fn write_number(desk: &mut Desk<'_>, at: Va, value: u32) -> Result<(), Halt> {
    sake_winapi::step::refuse_fault(desk.guest.write_words(at, &[value]), MciCase::UnwritableMciStruct)
}

/// 頼み `reply` が続き `next` のものでない。
const fn crossed<T>() -> Result<T, Halt> {
    Err(Halt::Broken(Broken::State("別の頼みの答え")))
}

/// 続きを進める。
fn resumed(mut desk: Desk<'_>, next: Next, reply: MciReply) -> Move {
    let desk = &mut desk;
    match (next, reply) {
        (Next::Kind(call), MciReply::Text(kind)) => command::kind_known(call, Some(kind)),
        (Next::File(call, kind), MciReply::Text(file)) => command::file_known(desk, call, kind, file),
        (Next::Alias(call, file), MciReply::Text(alias)) => command::alias_known(desk, call, file, Some(alias)),
        (Next::Command { talk, callback }, MciReply::Text(text)) => string::commanded(desk, talk, callback, &text),
        (Next::Resolved { name, after }, MciReply::WaveFile(located)) => Ok(wave::read(located, name, after)),
        (Next::Loading { name, full, after }, MciReply::Read(read)) => wave::loaded(desk, (name, full), after, read),
        (Next::MovieNamed { answer }, MciReply::MoviePath(path)) => movie::named(desk, answer, &path),
        (Next::MovieLoading { id, path, answer }, MciReply::Read(read)) => movie::loaded(desk, (id, answer), path, read),
        (Next::Then(then), MciReply::Done) => finish(desk, then),
        (Next::Signalled { id, then }, MciReply::Signal(signal)) => wave::signalled(desk, id, then, signal),
        (Next::Lowered { signal, then }, MciReply::Done) => Ok(Step::Ask(MciAsk::Wait(signal), Next::Woken(then))),
        (Next::Woken(then), MciReply::Woken(Woken::Signaled(_))) => wave::after_wait(desk, then),
        (Next::Woken(_), MciReply::Woken(Woken::All | Woken::TimedOut | Woken::Alerted)) => Err(Halt::Broken(Broken::State("再生の終わりの待ちが印の外で解けた"))),
        (Next::Woken(_), MciReply::Woken(Woken::Refused)) => Err(refused(MciCase::UnstartableMciWait)),
        (
            Next::Kind(_) | Next::File(..) | Next::Alias(..) | Next::Command { .. } | Next::Resolved { .. } | Next::Loading { .. } | Next::MovieNamed { .. }
            | Next::MovieLoading { .. } | Next::Then(_) | Next::Signalled { .. } | Next::Lowered { .. } | Next::Woken(_) | Next::Never,
            _,
        ) => crossed(),
    }
}
