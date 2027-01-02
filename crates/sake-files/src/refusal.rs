//! 呼び出しを断る理由と、測っていない場合。

use sake_net_core::local::Trouble;

use crate::Unnamed;

/// 呼び出しを OS が断る理由。番号は OS の層が付ける。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 許されない操作 (`EPERM`)。
    NotPermitted,
    /// 無い名前 (`ENOENT`)。
    NoEntry,
    /// 探す内容も隙間も無い (`ENXIO`)。
    NothingThere,
    /// 開いていない記述子か、その向きに使えない記述子 (`EBADF`)。
    BadDescriptor,
    /// 権限が無い (`EACCES`)。
    Denied,
    /// 既に在る (`EEXIST`)。
    Exists,
    /// 名前は使われている (`EADDRINUSE`)。
    AddressInUse,
    /// この機械の番地でない (`EADDRNOTAVAIL`)。
    AddressNotAvailable,
    /// ネットワークに届かない (`ENETUNREACH`)。
    NetworkUnreachable,
    /// 相手の機械に届かない (`EHOSTUNREACH`)。
    HostUnreachable,
    /// 返事が無いまま時間が過ぎた (`ETIMEDOUT`)。
    TimedOut,
    /// 待たない接続を始めた (`EINPROGRESS`)。
    InProgress,
    /// 前の接続の途中 (`EALREADY`)。
    AlreadyInProgress,
    /// 失敗を知らせ終えた接続 (`ECONNABORTED`)。
    ConnectionAborted,
    /// 送り先が無い (`EDESTADDRREQ`)。
    NoDestination,
    /// もうつながっている (`EISCONN`)。
    AlreadyConnected,
    /// 相手のソケットの種類が違う (`EPROTOTYPE`)。
    WrongType,
    /// ディレクトリでない (`ENOTDIR`)。
    NotDirectory,
    /// ディレクトリである (`EISDIR`)。
    IsDirectory,
    /// 引数が誤っている (`EINVAL`)。
    Invalid,
    /// 記述子が足りない (`EMFILE`)。
    TooManyOpen,
    /// 位置を持たない (`ESPIPE`)。
    NotSeekable,
    /// 読む側が全て閉じたパイプ (`EPIPE`)。知らせるシグナルは OS の層が送る。
    NoReader,
    /// 相手が、届いた内容を読み残して閉じた (`ECONNRESET`)。
    ConnectionReset,
    /// 今は読むものが無い (`EAGAIN`)。待つかは OS の層が決める。
    WouldBlock,
    /// シンボリックリンクが多すぎる (`ELOOP`)。
    TooManyLinks,
    /// 空でない (`ENOTEMPTY`)。
    NotEmpty,
    /// 名前が長すぎる (`ENAMETOOLONG`)。
    TooLong,
    /// 名前に使えないバイトの並び (`EILSEQ`)。
    IllegalSequence,
    /// 読み取り専用の所への書き換え (`EROFS`)。
    ReadOnly,
    /// 使われている (`EBUSY`)。
    Busy,
    /// 位置か大きさが表せない (`EOVERFLOW`)。
    Overflow,
    /// 別の繋いだ所にまたがる (`EXDEV`)。
    CrossDevice,
    /// この種類のものにはできない操作 (`ENOTSUP`)。
    NotSupported,
    /// 置き場所が足りない (`ENOSPC`)。
    NoSpace,
    /// 置き場所の失敗 (`EIO`)。
    Io,
    /// その装置にはできない操作 (`ENODEV`)。
    NoDevice,
    /// 制御端末が無いのに `/dev/tty` を開いた (`ENXIO`)。
    NoControllingTerminal,
    /// 相手と繋がっていないソケット (`ENOTCONN`)。
    NotConnected,
    /// 伝文が長すぎる。
    MessageTooLong,
    /// ソケットでない記述子 (`ENOTSOCK`)。
    NotSocket,
    /// 待っている相手が居ない (`ECONNREFUSED`)。
    ConnectionRefused,
    /// ファイルに持てる大きさを超える (`EFBIG`)。
    FileTooLarge,
    /// プロセスのファイルの大きさの上限を超える (Linux は EFBIG と SIGXFSZ)。
    OverFileSizeLimit,
    /// 動いているプログラムを書こうとしたか、書けるように開いたファイルを実行しようとした (`ETXTBSY`)。
    Running,
    /// 求めた拡張属性が無い (`ENODATA`)。
    NoData,
}

/// 本物の答えをまだ確かめていない使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// 大文字と小文字を区別しない置き場所での、ASCII でない名前。
    NameBytes,
    /// 長さの上限を超える名前。
    LongName,
    /// 根のディレクトリそのものを作る・消す・動かす。
    Root,
    /// `AF_INET` のソケットの、番地と port の他の操作。
    InetOperation,
    /// 特権を持つ利用者。
    Superuser,
    /// POSIX の ACL を置く。
    AccessList,
    /// 読む側が全て閉じたパイプへの書き込み。
    NoReader,
    /// パイプの入れ物より多い書き込み。
    FullPipe,
    /// ソケットの送り側が待ち始めるかもしれない量。
    FullSocket,
    /// 伝文や区切りのあるソケットを相手にする接続。
    MessagePeer,
    /// 端末などの外の口への、ファイルの操作。
    Outside,
    /// 数を数える口の数が `u64::MAX` になる知らせ。
    FullCounter,
    /// 書き込みの終わりが 64 ビットの位置を超える。
    FarWrite,
    /// 在るものを置き換えない、名前の付け替え。
    KeepingRename,
    /// 時刻を頼まれた値にする。
    Times,
    /// ディレクトリの列挙。
    Listing,
    /// `/proc` の、知らない名前か、知っている名前の大きさ・時刻・変更。
    Processes,
}

/// 操作が答えを返せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    /// OS が断る。
    Refused(Refusal),
    /// 本物の答えを確かめていない。実行を止める。
    Unmeasured(Case),
    /// 名前をたどった先が、名前の無いもの (`/proc/<番号>/fd` のリンクの指すパイプや外の口)。開く・示す・権限を確かめるの他は扱わない。
    Unnamed(Unnamed),
    /// 内部の表が食い違っている。
    Broken(&'static str),
}

impl std::convert::From<Trouble> for Failure {
    fn from(trouble: Trouble) -> Failure {
        match trouble {
            Trouble::NoReader => Refusal::NoReader.into(),
            Trouble::WouldBlock => Refusal::WouldBlock.into(),
            Trouble::ConnectionReset => Refusal::ConnectionReset.into(),
            Trouble::ConnectionRefused => Refusal::ConnectionRefused.into(),
            Trouble::NotConnected => Refusal::NotConnected.into(),
            Trouble::NotPermitted => Refusal::NotPermitted.into(),
            Trouble::MessageTooLong => Refusal::MessageTooLong.into(),
            Trouble::Unmeasured => Failure::Unmeasured(Case::FullSocket),
            Trouble::Broken(what) => Failure::Broken(what),
        }
    }
}

impl std::convert::From<Refusal> for Failure {
    fn from(refusal: Refusal) -> Failure {
        Failure::Refused(refusal)
    }
}

/// 操作の答え。
pub type Answer<T> = Result<T, Failure>;
