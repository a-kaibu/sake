//! エラー番号 (Linux の errno)。

/// システムコールの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errno {
    /// EPERM: 許されていない。
    NotPermitted,
    /// ESRCH: 空きが無い (set_thread_area の番号)。
    NoProcess,
    /// EBADF: 開いていない記述子か、その向きに使えない記述子。
    BadDescriptor,
    /// ENOMEM: メモリか番地の範囲が無い。
    NoMemory,
    /// EACCES: その向きでは使えない。
    Access,
    /// EFAULT: 触れられない番地。
    BadAddress,
    /// EBUSY: 既に届けてある。
    Busy,
    /// EEXIST: 既にある。
    Exists,
    /// ENODEV: その記述子は対応づけられない。
    NoDevice,
    /// EINVAL: 引数が正しくない。
    Invalid,
    /// ENOTTY: 端末でない記述子への、端末への命令。
    NotTerminal,
    /// ESPIPE: 位置を持たない。
    NotSeekable,
    /// ENOSYS: その番号のシステムコールは無い。
    NoCall,
}

impl Errno {
    /// errno の数値。
    ///
    /// # 契約
    /// - 後: i386 の Linux の errno の数値 @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: 1 <= v && v <= 38})]
    pub const fn number(self) -> u32 {
        match self {
            Errno::NotPermitted => 1,
            Errno::NoProcess => 3,
            Errno::BadDescriptor => 9,
            Errno::NoMemory => 12,
            Errno::Access => 13,
            Errno::BadAddress => 14,
            Errno::Busy => 16,
            Errno::Exists => 17,
            Errno::NoDevice => 19,
            Errno::Invalid => 22,
            Errno::NotTerminal => 25,
            Errno::NotSeekable => 29,
            Errno::NoCall => 38,
        }
    }
}
