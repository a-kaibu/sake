//! 済んだ読み書きの結果。

use sake_save::Save;
use sake_winapi::error::WinError;

use crate::pipe::codes::{BAD_PIPE, BROKEN_PIPE, NO_DATA, PIPE_BUSY, PIPE_CONNECTED, PIPE_LISTENING, PIPE_NOT_CONNECTED};

/// 済んだ読み書きの結果 (OVERLAPPED の Internal に書く番号と、関数の最後のエラー)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Status {
    /// 済んだ。
    Success,
    /// ファイルの終わりからの読み込み。
    EndOfFile,
    /// 他のハンドルの錠とぶつかる範囲の読み込み。
    Locked,
    /// 記憶域が拒んだ。
    Denied,
    /// 取り消した。
    Cancelled,
    /// 読んでいる間に受け取り先へ書けなくなった。
    BadBuffer,
    /// 終わりが符号つきの 64 ビットに収まらない読み出し。
    InvalidParameter,
    /// 掛けられない錠。
    LockNotGranted,
    /// 外す錠が無い。
    RangeNotLocked,
    /// 待つ間に相手の端が閉じた。
    PipeBroken,
    /// 64 ビットをあふれる錠の範囲。
    InvalidLockRange,
    /// その端ではできない頼み。
    InvalidRequest,
    /// サーバーが切ったパイプ。
    PipeDisconnected,
    /// もうつながっているパイプ。
    PipeConnected,
    /// 相手の端が閉じたパイプ。
    PipeClosing,
    /// 相手を待っているパイプ。
    PipeListening,
    /// 読むものの無い、待たない端。
    PipeEmpty,
    /// 済んでいない読み書きのあるパイプ。
    PipeBusy,
    /// 頼みに合わない段階か読み方のパイプ。
    InvalidPipeState,
    /// 読み残しのあるメッセージ。
    MoreData,
}

impl Status {
    /// 済んだ読み書きの結果の、最後のエラー。
    ///
    /// # 契約
    /// - 後: 済んだ結果は無し、他はその失敗のエラー番号 @test(only_success_leaves_no_error) @test(sake::guests asyncio::the_default_host_matches_windows)
    #[must_use]
    pub const fn error(self) -> Option<WinError> {
        match self {
            Status::Success => None,
            Status::EndOfFile => Some(WinError::HANDLE_EOF),
            Status::Locked | Status::LockNotGranted => Some(WinError::LOCK_VIOLATION),
            Status::Denied => Some(WinError::ACCESS_DENIED),
            Status::Cancelled => Some(WinError::OPERATION_ABORTED),
            Status::BadBuffer => Some(WinError::BUFFER_LOST),
            Status::InvalidParameter => Some(WinError::INVALID_PARAMETER),
            Status::RangeNotLocked => Some(WinError::NOT_LOCKED),
            Status::PipeBroken => Some(BROKEN_PIPE),
            Status::InvalidLockRange => Some(WinError::INVALID_LOCK_RANGE),
            Status::InvalidRequest => Some(WinError::INVALID_FUNCTION),
            Status::PipeDisconnected => Some(PIPE_NOT_CONNECTED),
            Status::PipeConnected => Some(PIPE_CONNECTED),
            Status::PipeClosing | Status::PipeEmpty => Some(NO_DATA),
            Status::PipeListening => Some(PIPE_LISTENING),
            Status::PipeBusy => Some(PIPE_BUSY),
            Status::InvalidPipeState => Some(BAD_PIPE),
            Status::MoreData => Some(WinError::MORE_DATA),
        }
    }

    /// NTSTATUS の番号。
    ///
    /// # 契約
    /// - 後: STATUS_SUCCESS・STATUS_END_OF_FILE・STATUS_FILE_LOCK_CONFLICT・STATUS_ACCESS_DENIED・STATUS_CANCELLED・STATUS_ACCESS_VIOLATION・STATUS_INVALID_PARAMETER・STATUS_LOCK_NOT_GRANTED・STATUS_RANGE_NOT_LOCKED・STATUS_PIPE_BROKEN・STATUS_INVALID_LOCK_RANGE・STATUS_INVALID_DEVICE_REQUEST・STATUS_PIPE_DISCONNECTED・STATUS_PIPE_CONNECTED・STATUS_PIPE_CLOSING・STATUS_PIPE_LISTENING・STATUS_PIPE_EMPTY・STATUS_PIPE_BUSY・STATUS_INVALID_PIPE_STATE・STATUS_BUFFER_OVERFLOW @test(sake::guests asyncio::the_default_host_matches_windows)
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Status::Success => 0,
            Status::EndOfFile => 0xC000_0011,
            Status::Locked => 0xC000_0054,
            Status::Denied => 0xC000_0022,
            Status::Cancelled => 0xC000_0120,
            Status::BadBuffer => 0xC000_0005,
            Status::InvalidParameter => 0xC000_000D,
            Status::LockNotGranted => 0xC000_0055,
            Status::RangeNotLocked => 0xC000_007E,
            Status::PipeBroken => 0xC000_014B,
            Status::InvalidLockRange => 0xC000_01A1,
            Status::InvalidRequest => 0xC000_0010,
            Status::PipeDisconnected => 0xC000_00B0,
            Status::PipeConnected => 0xC000_00B2,
            Status::PipeClosing => 0xC000_00B1,
            Status::PipeListening => 0xC000_00B3,
            Status::PipeEmpty => 0xC000_00D9,
            Status::PipeBusy => 0xC000_00AE,
            Status::InvalidPipeState => 0xC000_00AD,
            Status::MoreData => 0x8000_0005,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Status;

    #[test]
    fn only_success_leaves_no_error() {
        assert_eq!(Status::Success.error(), None);
        for status in [Status::EndOfFile, Status::Locked, Status::Cancelled, Status::PipeBroken, Status::MoreData] {
            assert!(status.error().is_some());
        }
    }
}
