//! 位置を渡す読み書きの Kani ハーネス。対象関数と入力範囲は docs/proofs.tsv。

use super::{Quiet, Status, answer, fits, quieter, reports, start_of};
use crate::win::error::WinError;

fn any_status() -> Status {
    match kani::any::<u8>() {
        0 => Status::Success,
        1 => Status::EndOfFile,
        2 => Status::Locked,
        3 => Status::Denied,
        4 => Status::Cancelled,
        5 => Status::BadBuffer,
        6 => Status::InvalidParameter,
        7 => Status::LockNotGranted,
        8 => Status::RangeNotLocked,
        9 => Status::PipeBroken,
        10 => Status::InvalidLockRange,
        11 => Status::InvalidRequest,
        12 => Status::PipeDisconnected,
        13 => Status::PipeConnected,
        14 => Status::PipeClosing,
        15 => Status::PipeListening,
        16 => Status::PipeEmpty,
        17 => Status::PipeBusy,
        18 => Status::InvalidPipeState,
        _ => Status::MoreData,
    }
}

/// 番号と最後のエラーの組は、GetOverlappedResult の表 (guest/crt/overlapped.c の ERRORS) と同じ。失敗の番号だけに最後のエラーがある。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_statuses() {
    let status = any_status();
    let error = match status.code() {
        0 => None,
        0xC000_0005 => Some(998),
        0xC000_0011 => Some(38),
        0xC000_0022 => Some(5),
        0xC000_0054 => Some(33),
        0xC000_0120 => Some(995),
        0xC000_000D => Some(87),
        0xC000_0055 => Some(33),
        0xC000_007E => Some(158),
        0xC000_014B => Some(109),
        0xC000_01A1 => Some(307),
        0xC000_0010 => Some(1),
        0xC000_00B0 => Some(233),
        0xC000_00B2 => Some(535),
        0xC000_00B1 => Some(232),
        0xC000_00B3 => Some(536),
        0xC000_00D9 => Some(232),
        0xC000_00AE => Some(231),
        0xC000_00AD => Some(230),
        0x8000_0005 => Some(234),
        _ => unreachable!(),
    };
    assert_eq!(status.error().map(WinError::number), error);
    assert_eq!(status.code() >> 31 != 0, error.is_some());
}

/// 位置は、負でない値はそのまま。負の値は、書き込みの -1 が終わり、FILE_FLAG_OVERLAPPED でないファイルの -2 が今の位置で、他は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_offsets() {
    let (offset, reading, asynchronous): (u64, bool, bool) = (kani::any(), kani::any(), kani::any());
    let (position, length): (u64, u64) = (kani::any(), kani::any());
    let start = start_of(offset, reading, asynchronous, position, length);
    match offset.cast_signed() {
        0.. => assert_eq!(start, Some(offset)),
        -1 => assert_eq!(start, (!reading).then_some(length)),
        -2 => assert_eq!(start, (!asynchronous).then_some(position)),
        _ => assert_eq!(start, None),
    }
}

/// FILE_FLAG_OVERLAPPED のファイルの読み込みだけが、結果によらず ERROR_IO_PENDING で答える。知らせを省くのは、省く印があって TRUE で答えた転送だけ。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_answers() {
    let (asynchronous, reading, quiet): (bool, bool, bool) = (kani::any(), kani::any(), kani::any());
    let status = any_status();
    let answered = answer(asynchronous, reading, status);
    if asynchronous && reading {
        assert_eq!(answered, Some(WinError::IO_PENDING));
    } else {
        assert_eq!(answered, status.error());
    }
    assert_eq!(reports(quiet, answered), !quiet || answered.is_some());
}

/// 旗は足すだけで消えず、知らないビットと、FILE_FLAG_OVERLAPPED でないファイルの 0 でない旗は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_notification_modes() {
    let flags: u32 = kani::any();
    let before = if kani::any() { Some(Quiet { port: kani::any(), handle: kani::any() }) } else { None };
    let after = quieter(before, flags);
    assert_eq!(after.is_some(), flags <= 3 && (before.is_some() || flags == 0));
    if let Some(after) = after {
        let before = before.unwrap_or_default();
        assert_eq!(after, Quiet { port: before.port || flags & 1 != 0, handle: before.handle || flags & 2 != 0 });
    }
}

/// 範囲の終わりが符号つきの 64 ビットに収まるものだけを受ける。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_ranges_fit() {
    let (at, len): (u64, u32) = (kani::any(), kani::any());
    assert_eq!(fits(at, len), u128::from(at) + u128::from(len) < 1 << 63);
}
