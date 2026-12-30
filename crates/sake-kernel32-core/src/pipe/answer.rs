//! 済んだパイプの呼び出しの答えを、呼んだスレッドのバッファへ書く。

#[cfg(test)]
mod tests;

use sake_core::end::Broken;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::error::{Side, WinError};
use crate::notice::{Sheet, finished, settled};
use crate::status::Status;
use crate::sync::EndKey;
use crate::word::FALSE;

use super::info::message_left;
use super::link::{Done, Mode};
use super::table::short;
use super::table::types::{Asked, Notice, Outs};

/// 答えを書くのに要る、端の問い合わせの答え。
pub trait Answering: Sheet {
    /// 端 `end` の問い合わせの答え (書く所と値)。
    ///
    /// # Errors
    ///
    /// つながりから外れていれば内部の不変条件の違反。
    fn told(&self, end: EndKey, mode: Mode, asked: Asked) -> Result<[(u32, u32); 4], Broken>;
}

/// 書く値: バイトと、バッファと、数と書く所。
struct Writes {
    status: Status,
    bytes: Vec<u8>,
    buffer: Va,
    numbers: [(u32, u32); 4],
}

/// 読み書きの転送量の一つ。
fn counted(status: Status, bytes: Vec<u8>, buffer: Va, (at, len): (Va, usize)) -> Result<Writes, Halt> {
    Ok(Writes { status, bytes, buffer, numbers: [(at.get(), short(len).map_err(Halt::Broken)?), (0, 0), (0, 0), (0, 0)] })
}

/// 答え `done` の、`outs` の所へ書くもの。失敗と書くものの無い成功は `Err` の状態。
fn writes<S: Answering + ?Sized>(sheet: &S, done: Done, outs: Outs) -> Result<Result<Writes, Status>, Halt> {
    let number = |len: usize| short(len).map_err(Halt::Broken);
    Ok(Ok(match (done, outs) {
        (Done::Refused(status) | Done::Failed(status), Outs::Read { .. } | Outs::Write { .. } | Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. }) => return Ok(Err(status)),
        (Done::Fine, Outs::Nothing) => return Ok(Err(Status::Success)),
        (Done::Read(bytes, more), Outs::Read { buffer, count }) => {
            let len = bytes.len();
            counted(if more { Status::MoreData } else { Status::Success }, bytes, buffer, (count, len))?
        }
        (Done::Wrote(len), Outs::Write { count }) => counted(Status::Success, Vec::new(), Va::new(0), (count, len))?,
        (Done::Peeked { bytes, held, left }, Outs::Peek([buffer, count, available, rest])) => {
            let len = number(bytes.len())?;
            let left = match left {
                Some(left) => number(left)?,
                None => message_left(len),
            };
            Writes { status: Status::Success, bytes, buffer: Va::new(buffer), numbers: [(count, len), (available, number(held)?), (rest, left), (0, 0)] }
        }
        (Done::Looked(mode), Outs::Asked { end, at }) => Writes { status: Status::Success, bytes: Vec::new(), buffer: Va::new(0), numbers: sheet.told(end, mode, at).map_err(Halt::Broken)? },
        (Done::Fine | Done::Read(..) | Done::Wrote(_) | Done::Peeked { .. } | Done::Looked(_), Outs::Read { .. } | Outs::Write { .. } | Outs::Nothing | Outs::Peek(_) | Outs::Asked { .. }) => {
            return Err(Halt::Broken(Broken::State("パイプの答えと書く所の種類")));
        }
    }))
}

/// 済んだ呼び出しの答えをゲストへ書く。
///
/// # Errors
///
/// 呼び出しと書く所の種類が合わないか、数を書けなければ [`Halt`]。
///
/// # 契約
/// - 後: 読んだか見たバイト・数を書いて TRUE (最後のエラーは変えない)。メッセージの読み残しは書いた後で ERROR_MORE_DATA、失敗は何も書かずにそのエラーで FALSE。バッファに書けなければ数を書いた後でその誤り @test(a_finished_call_writes_its_answer)
pub fn answer<S: Answering + ?Sized>(sheet: &mut S, done: Done, outs: Outs, notice: Option<Notice>) -> Result<Answer, Halt> {
    let Writes { status, bytes, buffer, numbers } = match writes(sheet, done, outs)? {
        Ok(writes) => writes,
        Err(status) => return finished(sheet, notice, status, 0),
    };
    // 数は、バッファに書けなくても書く (guest/pipe.golden の peek.badbuffer)。バッファの無い覗き見は、数だけを書く。
    let fault = if bytes.is_empty() || buffer == Va::new(0) {
        None
    } else {
        match sheet.write(buffer, &bytes) {
            Ok(()) => None,
            Err(Halt::Fault(fault)) => Some(fault),
            Err(halt @ (Halt::Refused(_) | Halt::Exhausted(_) | Halt::Storage(_) | Halt::Broken(_))) => return Err(halt),
        }
    };
    for (at, number) in numbers {
        if at != 0 {
            sheet.write(Va::new(at), &number.to_le_bytes())?;
        }
    }
    let [(_, len), ..] = numbers;
    match fault {
        Some(fault) => {
            if let Some(notice) = notice {
                settled(sheet, notice, status, len)?;
            }
            Ok(Answer::fail(WinError::of_buffer(fault, Side::Out), FALSE))
        }
        None => finished(sheet, notice, status, len),
    }
}
