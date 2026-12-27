//! 記憶域の要求にならない OVERLAPPED (パイプと NUL の読み書き、LockFileEx・UnlockFileEx) の、結果の置き場と済んだ知らせのイベント。
//!
//! 呼ぶと Internal が STATUS_PENDING になり、要求が装置に届いて済めば (失敗でも)、Internal に NTSTATUS、InternalHigh に
//! 転送量が入り、イベントがシグナルになる。その前に断られた要求は STATUS_PENDING を残す
//! (Windows 実機 guest/overlap.golden と guest/overlapedge.golden)。ファイルの読み書きは [`crate::files`] が扱う。

#[cfg(test)]
pub(crate) mod tests;

use kome::ObjectId;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::counts::Halves32;
use crate::error::WinError;
use crate::files::overlapped::{Asked, Cursor, Outcome, offset_of, pending, start_of, words};
use crate::handles::Object;
use crate::pipe::table::types::Notice;
use crate::status::Status;
use crate::word::{FALSE, TRUE};

/// 呼んだプロセスのゲストのメモリと、ハンドルと、合図。
pub trait Sheet {
    /// 呼んだプログラムの番地の幅。
    fn width(&self) -> Word;

    /// ハンドル `handle` の指すもの。
    fn object(&self, handle: u32) -> Option<Object>;

    /// `at` から `into` の長さを読む。
    ///
    /// # Errors
    ///
    /// 読めなければ [`Halt::Fault`]。
    fn read(&mut self, at: Va, into: &mut [u8]) -> Result<(), Halt>;

    /// `at` に `bytes` を書く。
    ///
    /// # Errors
    ///
    /// 書けなければ [`Halt::Fault`]。
    fn write(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt>;

    /// 合図 `object` を `value` にする。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn signal(&mut self, object: ObjectId, value: u64) -> Result<(), Halt>;

    /// `object` の保持を一つ足す。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn retain(&mut self, object: ObjectId) -> Result<(), Halt>;

    /// `object` の保持を一つ減らす。
    ///
    /// # Errors
    ///
    /// kome が拒めば [`Halt`]。
    fn release(&mut self, object: ObjectId) -> Result<(), Halt>;
}

/// 読んだ OVERLAPPED。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    /// 置き場 (先頭は Internal と InternalHigh)。
    pub base: Va,
    /// 位置の下と上の 32 ビット。
    pub offset: [u32; 2],
    /// 済めばシグナルになるイベントのハンドル (0 は無し)。
    pub event: u32,
}

/// 32 ビットの語の並びを読む。
fn read_words<const N: usize, S: Sheet + ?Sized>(sheet: &mut S, at: Va) -> Result<[u32; N], Halt> {
    let mut words = [[0u8; 4]; N];
    sheet.read(at, words.as_flattened_mut())?;
    Ok(words.map(u32::from_le_bytes))
}

/// OVERLAPPED を読む。
///
/// # Errors
///
/// 触れられなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: 位置とイベント @test(a_request_reads_its_position_and_event)
pub fn area<S: Sheet + ?Sized>(sheet: &mut S, at: u32) -> Result<Area, Halt> {
    let base = Va::new(at);
    read_words::<2, S>(sheet, base)?;
    let [low, high, event] = read_words(sheet, offset_of(sheet.width(), base))?;
    Ok(Area { base, offset: [low, high], event })
}

/// OVERLAPPED を読み、Internal を STATUS_PENDING にする (InternalHigh は変えない)。
///
/// # Errors
///
/// 触れられなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: [`area`] の値。Internal は STATUS_PENDING @test(a_request_reads_its_position_and_event)
pub fn begun<S: Sheet + ?Sized>(sheet: &mut S, at: u32) -> Result<Area, Halt> {
    let area = area(sheet, at)?;
    let width = sheet.width();
    sheet.write(area.base, &pending(width))?;
    Ok(area)
}

/// ハンドル `handle` のイベント。
///
/// # Errors
///
/// イベントでないハンドルは ERROR_INVALID_HANDLE。
///
/// # 契約
/// - 後: 0 は `None`、イベントならその合図 @test(a_request_reads_its_position_and_event)
pub fn event_of<S: Sheet + ?Sized>(sheet: &S, handle: u32) -> Result<Option<ObjectId>, WinError> {
    if handle == 0 {
        return Ok(None);
    }
    match sheet.object(handle) {
        Some(Object::Event(event)) => Ok(Some(event.object)),
        Some(_) | None => Err(WinError::INVALID_HANDLE),
    }
}

/// 読み書きの OVERLAPPED があれば、そのイベントと位置を確かめて要求を始める。
///
/// # Errors
///
/// イベントに合図を送れなければ [`Halt`]。
///
/// # 契約
/// - 後: 無ければ `None`、あればイベントをシグナルでなくして結果を書く所。イベントでないハンドルは ERROR_INVALID_HANDLE、[`start_of`] の拒む位置はイベントをシグナルでなくした後で ERROR_INVALID_PARAMETER @test(a_request_reads_its_position_and_event)
/// - 順序: イベント → 位置
pub fn placed<S: Sheet + ?Sized>(sheet: &mut S, area: Option<Area>, reading: bool) -> Result<Result<Option<Notice>, WinError>, Halt> {
    let Some(Area { base, offset: [low, high], event }) = area else { return Ok(Ok(None)) };
    let silent = event & 1 != 0;
    let event = match event_of(sheet, event) {
        Ok(event) => event,
        Err(error) => return Ok(Err(error)),
    };
    if let Some(event) = event {
        sheet.signal(event, 0)?;
    }
    // パイプと NUL は位置を使わないので、渡された位置の正しさだけを見る。
    Ok(match start_of(Halves32 { low, high }.quad(), Asked { reading, asynchronous: false }, Cursor { position: 0, length: 0 }) {
        Some(_) => Ok(Some(Notice { base, event, silent })),
        None => Err(WinError::INVALID_PARAMETER),
    })
}

/// 要求が済んだ: 結果を書き、イベントをシグナルにする。
///
/// # Errors
///
/// 書けなければ [`Halt::Fault`]。
///
/// # 契約
/// - 後: Internal が `status`、InternalHigh が `count`、イベントがシグナル @test(a_settled_request_is_filled)
pub fn settled<S: Sheet + ?Sized>(sheet: &mut S, notice: Notice, status: Status, count: u32) -> Result<(), Halt> {
    let filled = words(sheet.width(), Outcome { status: status.code(), count });
    sheet.write(notice.base, &filled)?;
    match notice.event {
        Some(event) => sheet.signal(event, 1),
        None => Ok(()),
    }
}

/// 待たずに済んだか、待ちの解けた要求の答え。
///
/// # Errors
///
/// 書けなければ [`Halt`]。
///
/// # 契約
/// - 後: OVERLAPPED があれば [`settled`] の結果を書き、成功なら TRUE (最後のエラーは変えない)、失敗はその最後のエラーで FALSE @test(a_settled_request_is_filled)
pub fn finished<S: Sheet + ?Sized>(sheet: &mut S, notice: Option<Notice>, status: Status, count: u32) -> Result<Answer, Halt> {
    if let Some(notice) = notice {
        settled(sheet, notice, status, count)?;
    }
    Ok(match status.error() {
        Some(error) => Answer::fail(error, FALSE),
        None => Answer::new(TRUE),
    })
}

/// 待つ間、イベントを保持する (ハンドルが閉じられても、済んだときに同じイベントをシグナルにする)。
///
/// # Errors
///
/// 保持できなければ [`Halt`]。
///
/// # 契約
/// - 後: イベントがあれば、保持を一つ足す @test(a_settled_request_is_filled)
pub fn kept<S: Sheet + ?Sized>(sheet: &mut S, notice: Notice) -> Result<(), Halt> {
    match notice.event {
        Some(event) => sheet.retain(event),
        None => Ok(()),
    }
}

/// 待ちが済んだので、[`kept`] のイベントを放す。
///
/// # Errors
///
/// 放せなければ [`Halt`]。
///
/// # 契約
/// - 後: イベントがあれば、保持を一つ減らす @test(a_settled_request_is_filled)
pub fn left<S: Sheet + ?Sized>(sheet: &mut S, notice: Notice) -> Result<(), Halt> {
    match notice.event {
        Some(event) => sheet.release(event),
        None => Ok(()),
    }
}
