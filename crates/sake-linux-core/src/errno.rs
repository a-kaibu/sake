//! エラー番号 (Linux の errno)。

/// システムコールの失敗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Errno {
    /// 引数と環境が長すぎる (E2BIG)。
    ArgumentsTooLong,
    /// 実行ファイルの形でない (ENOEXEC)。
    NotExecutable,
    /// 動いているプログラムか、書けるように開いたファイル (ETXTBSY)。
    Running,
    /// EMSGSIZE: 伝文が長すぎる。
    MessageTooLong,
    /// EPERM: 許されていない。
    NotPermitted,
    /// ESRCH: 空きが無い (set_thread_area の番号)。
    NoProcess,
    /// EUSERS: 利用者が多すぎる (時刻の名前空間に、他のスレッドのあるプロセスは入れない)。
    TooManyUsers,
    /// ECHILD: 待つ子が無い。
    NoChild,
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
    /// 読み取り専用 (`EROFS`)。
    ReadOnly,
    /// EEXIST: 既にある。
    Exists,
    /// EXDEV: 別の置き場所にまたがる。
    CrossDevice,
    /// ENODEV: その記述子は対応づけられない。
    NoDevice,
    /// EINVAL: 引数が正しくない。
    Invalid,
    /// ENOTTY: 端末でない記述子への、端末への命令。
    NotTerminal,
    /// ESPIPE: 位置を持たない。
    NotSeekable,
    /// ENOENT: 無い名前。
    NoEntry,
    /// EIO: 置き場所の失敗。
    Io,
    /// ENXIO: 探す内容も隙間も無い。
    NothingThere,
    /// EAGAIN: 待たずにはできない。
    Again,
    /// ENOTDIR: ディレクトリでない。
    NotDirectory,
    /// EISDIR: ディレクトリである。
    IsDirectory,
    /// ENFILE: 開いたものを置く所が足りない。
    TooManyInSystem,
    /// EMFILE: 記述子が足りない。
    TooManyOpen,
    /// EFBIG: 大きすぎるファイル。
    TooLarge,
    /// ENOSPC: 置き場所が足りない。
    NoSpace,
    /// EPIPE: 読む側の無いパイプ。
    NoReader,
    /// ERANGE: 答えが入りきらない。
    Range,
    /// ENODATA: 求めた拡張属性が無い。
    NoData,
    /// ENAMETOOLONG: 長すぎる名前。
    TooLong,
    /// 名前に使えないバイトの並び (`EILSEQ`)。
    IllegalSequence,
    /// ENOTEMPTY: 空でないディレクトリ。
    NotEmpty,
    /// ELOOP: シンボリックリンクが多すぎる。
    TooManyLinks,
    /// EDEADLK: 待てば行き詰まる。
    Deadlock,
    /// EOVERFLOW: 答えの欄に収まらない。
    Overflow,
    /// EOPNOTSUPP: 対象がその操作を持たない。
    NotSupported,
    /// ENOSYS: その番号のシステムコールは無い。
    NoCall,
    /// EINTR: シグナルが呼び出しを中断した。
    Interrupted,
    /// ENOTSOCK。
    NotSocket,
    /// EPROTONOSUPPORT。
    ProtocolNotSupported,
    /// ESOCKTNOSUPPORT。
    KindNotSupported,
    /// EAFNOSUPPORT。
    FamilyNotSupported,
    /// ENOTCONN。
    NotConnected,
    /// ETIMEDOUT。
    TimedOut,
    /// EHOSTUNREACH。
    HostUnreachable,
    /// ECONNREFUSED。
    ConnectionRefused,
    /// ECONNRESET。
    ConnectionReset,
    /// EPROTOTYPE。
    WrongType,
    /// EADDRINUSE。
    AddressInUse,
    /// EADDRNOTAVAIL。
    AddressNotAvailable,
    /// ENETUNREACH。
    NetworkUnreachable,
    /// EINPROGRESS。
    InProgress,
    /// EALREADY。
    AlreadyInProgress,
    /// ECONNABORTED。
    ConnectionAborted,
    /// ENOPROTOOPT。
    NoSuchOption,
    /// ENOBUFS: 溜める場所が足りない。
    NoBuffers,
    /// EDESTADDRREQ。
    NoDestination,
    /// EISCONN。
    AlreadyConnected,
    /// ELIBBAD: 動的リンカが ELF でないか、動かせる CPU のものでない。
    BadLibrary,
    /// 選んだ型の伝文が無い (ENOMSG)。
    NoMessage,
    /// 待つ間に IPC の対象が消された (EIDRM)。
    Removed,
    /// ETIME: 決めた時間が過ぎた。
    Expired,
    /// ECANCELED: 取り消した。
    Canceled,
}

impl Errno {
    /// errno の数値。
    ///
    /// # 契約
    /// - 後: i386 の Linux の errno の数値 @test(sake-linux calls::tests::errors_come_back_as_negative_numbers)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: 1 <= v && v <= 125})]
    pub const fn number(self) -> u32 {
        match self {
            Errno::ArgumentsTooLong => 7,
            Errno::NotExecutable => 8,
            Errno::Running => 26,
            Errno::NotPermitted => 1,
            Errno::NoProcess => 3,
            Errno::TooManyUsers => 87,
            Errno::NoChild => 10,
            Errno::BadDescriptor => 9,
            Errno::NoMemory => 12,
            Errno::Access => 13,
            Errno::BadAddress => 14,
            Errno::Busy => 16,
            Errno::ReadOnly => 30,
            Errno::Exists => 17,
            Errno::CrossDevice => 18,
            Errno::NoDevice => 19,
            Errno::Invalid => 22,
            Errno::NotTerminal => 25,
            Errno::NotSeekable => 29,
            Errno::NoEntry => 2,
            Errno::Io => 5,
            Errno::NotSocket => 88,
            Errno::ProtocolNotSupported => 93,
            Errno::KindNotSupported => 94,
            Errno::FamilyNotSupported => 97,
            Errno::NotConnected => 107,
            Errno::ConnectionRefused => 111,
            Errno::TimedOut => 110,
            Errno::HostUnreachable => 113,
            Errno::ConnectionReset => 104,
            Errno::AlreadyConnected => 106,
            Errno::BadLibrary => 80,
            Errno::NoMessage => 42,
            Errno::Removed => 43,
            Errno::WrongType => 91,
            Errno::MessageTooLong => 90,
            Errno::AddressInUse => 98,
            Errno::AddressNotAvailable => 99,
            Errno::NetworkUnreachable => 101,
            Errno::InProgress => 115,
            Errno::AlreadyInProgress => 114,
            Errno::ConnectionAborted => 103,
            Errno::NoSuchOption => 92,
            Errno::NoBuffers => 105,
            Errno::NoDestination => 89,
            Errno::NothingThere => 6,
            Errno::Again => 11,
            Errno::NotDirectory => 20,
            Errno::IsDirectory => 21,
            Errno::TooManyInSystem => 23,
            Errno::TooManyOpen => 24,
            Errno::TooLarge => 27,
            Errno::NoSpace => 28,
            Errno::NoReader => 32,
            Errno::Range => 34,
            Errno::NoData => 61,
            Errno::TooLong => 36,
            Errno::IllegalSequence => 84,
            Errno::NotEmpty => 39,
            Errno::TooManyLinks => 40,
            Errno::Deadlock => 35,
            Errno::Overflow => 75,
            Errno::NotSupported => 95,
            Errno::NoCall => 38,
            Errno::Interrupted => 4,
            Errno::Expired => 62,
            Errno::Canceled => 125,
        }
    }
}
