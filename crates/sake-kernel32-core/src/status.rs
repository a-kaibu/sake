//! 済んだ読み書きの結果。

use sake_save::Save;

/// 済んだ読み書きの結果 (OVERLAPPED の Internal に書く番号と、関数の最後のエラー)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Status {
    /// 済んだ。
    #[save(1)]
    Success,
    /// ファイルの終わりからの読み込み。
    #[save(2)]
    EndOfFile,
    /// 他のハンドルの錠とぶつかる範囲の読み込み。
    #[save(3)]
    Locked,
    /// 記憶域が拒んだ。
    #[save(4)]
    Denied,
    /// 取り消した。
    #[save(5)]
    Cancelled,
    /// 読んでいる間に受け取り先へ書けなくなった。
    #[save(6)]
    BadBuffer,
    /// 終わりが符号つきの 64 ビットに収まらない読み出し。
    #[save(7)]
    InvalidParameter,
    /// 掛けられない錠。
    #[save(8)]
    LockNotGranted,
    /// 外す錠が無い。
    #[save(9)]
    RangeNotLocked,
    /// 待つ間に相手の端が閉じた。
    #[save(10)]
    PipeBroken,
    /// 64 ビットをあふれる錠の範囲。
    #[save(11)]
    InvalidLockRange,
    /// その端ではできない頼み。
    #[save(12)]
    InvalidRequest,
    /// サーバーが切ったパイプ。
    #[save(13)]
    PipeDisconnected,
    /// もうつながっているパイプ。
    #[save(14)]
    PipeConnected,
    /// 相手の端が閉じたパイプ。
    #[save(15)]
    PipeClosing,
    /// 相手を待っているパイプ。
    #[save(16)]
    PipeListening,
    /// 読むものの無い、待たない端。
    #[save(17)]
    PipeEmpty,
    /// 済んでいない読み書きのあるパイプ。
    #[save(18)]
    PipeBusy,
    /// 頼みに合わない段階か読み方のパイプ。
    #[save(19)]
    InvalidPipeState,
    /// 読み残しのあるメッセージ。
    #[save(20)]
    MoreData,
}

impl Status {
    /// NTSTATUS の番号。
    ///
    /// # 契約
    /// - 後: STATUS_SUCCESS・STATUS_END_OF_FILE・STATUS_FILE_LOCK_CONFLICT・STATUS_ACCESS_DENIED・STATUS_CANCELLED・STATUS_ACCESS_VIOLATION・STATUS_INVALID_PARAMETER・STATUS_LOCK_NOT_GRANTED・STATUS_RANGE_NOT_LOCKED・STATUS_PIPE_BROKEN・STATUS_INVALID_LOCK_RANGE・STATUS_INVALID_DEVICE_REQUEST・STATUS_PIPE_DISCONNECTED・STATUS_PIPE_CONNECTED・STATUS_PIPE_CLOSING・STATUS_PIPE_LISTENING・STATUS_PIPE_EMPTY・STATUS_PIPE_BUSY・STATUS_INVALID_PIPE_STATE・STATUS_BUFFER_OVERFLOW @test(sake::guests asyncio::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号は変種ごとの定数で、範囲に意味が無い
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
