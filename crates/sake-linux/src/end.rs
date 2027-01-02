//! 実行の終わり方。ゲストの結果、対応範囲の外、資源の上限、ホストの失敗、ランタイム内部の障害を一つの値へ潰さない。

use sake_core::end::Broken;
use sake_core::host::StorageError;
use sake_process::abort::Abort;

use crate::elf;
pub use sake_linux_core::signal::{DefaultAction, Signal};

/// このランタイムの対応範囲に無いもの。ゲストの誤りではない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// プロセスを止めるシグナルの、既定の動作。
    Stop(Signal),
    /// 参照実行器が扱わない命令。
    Instruction {
        /// 命令のアドレス。
        pc: u64,
        /// 命令の先頭から読めたバイト列。
        bytes: Vec<u8>,
    },
    /// 番地の全てを同じに読み書きできないセグメントを、セグメントレジスタへ読み込んだ。
    Segment {
        /// 命令のアドレス。
        pc: u64,
        /// セレクタ。
        selector: u16,
    },
    /// 遠い分岐か復帰で、64 ビットのプロセスが 32 ビットのコードへ移った。
    Compatibility {
        /// 命令のアドレス。
        pc: u64,
        /// コードセグメントのセレクタ。
        selector: u16,
    },
    /// この CPU か、この形の動作では移れない関数へ、シグナルを配る。
    Handler {
        /// 命令のアドレス。
        pc: u64,
        /// シグナル。
        signal: Signal,
    },
    /// 実装していないシステムコール。値は番号。
    Call(u32),
    /// 実装しているシステムコールの、扱わない使い方。
    Use {
        /// システムコールの番号。
        call: u32,
        /// 扱わない使い方。
        case: Case,
    },
    /// 扱わない形の実行ファイル。
    Image(elf::Feature),
    /// 中身の行も持つ記述子 (数を数える口、epoll、inotify、pidfd、io_uring、seccomp の通知) の `fdinfo` を読む。
    DescriptorDetails,
}

/// 実装しているシステムコールの、扱わない使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// 大きなページ (`MAP_HUGETLB`)。
    HugePages,
    /// io_uring の IOPOLL・SQPOLL・`R_DISABLED`・`NO_MMAP`。
    RingSetup,
    /// io_uring の操作か、要求のつなぎと排出の指定。値は操作の番号。
    RingOperation(u8),
    /// `io_uring_register` の `PROBE` の他の操作。値は操作の番号。
    RingRegister(u32),
    /// io_uring の答えがそろっていないのに、そろうのを待つ。
    RingWait,
    /// io_uring の、待たないと終わらない操作。
    RingBlocked,
    /// io_uring の輪の、番地を指定する・分け合わない・輪より長い対応づけ。
    RingMapping,
    /// ソケットの節と、番号が 0 の文字装置を `mknod` で作る。
    SpecialFile,
    /// AF_UNIX の他の家族のソケット。
    SocketFamily,
    /// `socketcall` のうち `socket` と `connect` の他の呼び出し。
    SocketOperation,
    /// メモリに留めるマッピング (`MAP_LOCKED`)。
    Locked,
    /// 値の足りないままの `semop`。
    EndlessSemaphore,
    /// 持ち主の放さないファイルの鍵を待つ `flock`。
    EndlessLock,
    /// 送り手の来ない伝文の受け取りか、空きのできない列への送り。
    EndlessMessage,
    /// 通知を限りなく待つ。
    EndlessNotification,
    /// ソケット、端末、`/proc`、他の epoll の見張りと、`EPOLLEXCLUSIVE`。
    Watching,
    /// 写しに渡さない指定、ファイルに穴を空ける指定、先にページを置く指定の madvise と、ファイルの内容に戻す `MADV_DONTNEED`。
    MemoryAdvice,
    /// 分け合う所とファイルの対応づけを伸ばすか動かす mremap と、`MREMAP_DONTUNMAP`。
    Remapping,
    /// 下へ伸びるマッピングを自分で作る (`MAP_GROWSDOWN`)。
    GrowsDown,
    /// 標準の入出力 (パイプ) の、実行できる対応づけか `MAP_SHARED_VALIDATE`。答えがカーネルの版で変わる。
    PipeMapping,
    /// 伸びるマッピングの端までの権限の変更 (`PROT_GROWSDOWN`・`PROT_GROWSUP`)。
    GrowingProtection,
    /// 使っているセグメントを、番地の全てを同じに読み書きできないものへ替える (`set_thread_area`)。
    PartialSegment,
    /// パイプに届いている長さ・待たない読み書き・知らせと、端末の組に無い命令 (`ioctl`)。
    PipeControl,
    /// 端末を制御端末にする使い方 (`TIOCSCTTY`、セッションの長の `O_NOCTTY` なしの `open`) と、特権の要る端末の命令。
    ControllingTerminal,
    /// 起きるはずの無いことを限りなく待つか、届いたバイトを読まずに入力の終わりを待つ (`poll`)。
    EndlessPoll,
    /// ファイルの対応づけ (`mmap2`)。
    FileMapping,
    /// ファイルの、本物の答えを確かめていない使い方。
    File(sake_files::Case),
    /// 開くときの旗か、開いた後の旗の、扱わないもの (`O_PATH`・`O_DIRECT`・`O_NOATIME`・向き 3)。
    OpenFlags,
    /// 記述子への、扱わない命令 (`fcntl`)。
    DescriptorControl,
    /// `/proc/<番号>/loginuid` への書き込み。
    LoginUser,
    /// 権限の一部だけを持つ形 (`capset`)。
    Capabilities,
    /// 利用者やグループの番号と違う、ファイルを扱う番号 (`setfsuid`・`setfsgid`)。
    FileIdentity,
    /// 扱わない形の `clone` (親を止めずにメモリを分け合う形、終わったときのシグナルが SIGCHLD でない形)。
    Clone,
    /// 子がメモリを手放すのを待っている親を終わらせるシグナル。
    KillWaiter,
    /// `pidfd_send_signal` に `siginfo` を渡す送り方。
    SignalInformation,
    /// 扱わない `ptrace` の頼みか旗。
    Trace,
    /// 相手がこのプロセスだけのパイプを、限りなく待つ。
    EndlessPipe,
    /// 名前の無い所や、外へつながる記述子の状態を求める使い方 (`AT_EMPTY_PATH`)。
    EmptyPath,
    /// 名前の入れ替えか、消した名前を覆う印 (`renameat2`)。
    ExchangingRename,
    /// 他のプロセスの資源の上限 (`prlimit64`) か、実行の外のプロセスへのシグナル。
    OtherProcess,
    /// uname の答えや番地の割り当てを変える旗 (`personality`)。
    Personality,
    /// 資源の上限を替える (`prlimit64`)。
    ChangeLimit,
    /// 名前の読み書きと権限の読み取りでない命令 (`prctl`)。
    ProcessControl,
    /// 届くはずの無いシグナルを、限りなく待つ。
    EndlessSignal,
    /// 区間の番地を入れたまま、やり直せる区間を届ける (`rseq`)。
    ActiveSection,
    /// 使った CPU の時間か、他のプロセスか記述子の指す時計 (`clock_gettime`)。
    OtherClock,
    /// CPU の時間で進むタイマー (`ITIMER_VIRTUAL`・`ITIMER_PROF`)。
    CpuTimer,
    /// 他のスレッドを指すタイマー (`SIGEV_THREAD_ID`)。
    TimerThread,
    /// 待ちの列の付け替えか、優先度を渡す鍵 (`futex`)。
    Futex,
    /// 特権のある利用者の管理の呼び出しか、利用者の名前空間を作る `unshare`。
    Administration,
    /// 起こすものの無い待ちを、限りなく待つ (`futex`)。
    EndlessFutex,
    /// `SCHED_NORMAL` の他の順番の決め方と、`sched_setattr` の旗。
    Scheduling,
}

/// 実行の終わり方。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum End {
    /// プロセスが自分で終わった。値は親から見える終了コード。
    Exited(u8),
    /// シグナルで終わった。
    Signaled(Signal),
    /// 対応範囲に無いものに当たった。
    Unsupported(Unsupported),
    /// 実行ファイルが壊れている。
    BadImage(elf::Malformed),
    /// 引数と環境が、最初のスタックに置ける大きさを超える。
    ArgumentsTooLong,
    /// ゲストの結果でない理由 (実行量や資源の上限、ホストの指示、ランタイム内部の障害) で止まった。
    Aborted(Abort),
    /// ホストが、ゲストの結果へ対応づけられない失敗を返した。
    Host(StorageError),
}

impl From<Abort> for End {
    fn from(abort: Abort) -> End {
        End::Aborted(abort)
    }
}

/// 内部の状態の誤り `what` で実行を止める `End`。
pub(crate) const fn state(what: &'static str) -> End {
    End::Aborted(Abort::Broken(Broken::State(what)))
}
