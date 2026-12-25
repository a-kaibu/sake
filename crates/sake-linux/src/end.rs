//! 実行の終わり方。ゲストの結果、対応範囲の外、資源の上限、ホストの失敗、ランタイム内部の障害を一つの値へ潰さない。

use sake_core::end::Broken;
use sake_core::host::StorageError;
use sake_process::abort::Abort;

use crate::elf;

/// シグナル。番号は 1 から 64。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[flux_rs::refined_by(number: int)]
#[flux_rs::invariant(1 <= number && number <= 64)]
pub struct Signal(#[flux_rs::field(u8[number])] u8);

/// 既定の動作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Default {
    /// 終わらせる (コアを出すものも)。
    Ends,
    /// 捨てる。
    Ignored,
    /// 止める。
    Stops,
}

impl Signal {
    /// 不正な命令 (SIGILL)。
    pub const ILLEGAL_INSTRUCTION: Signal = Signal(4);
    /// ブレークポイントか単一ステップ (SIGTRAP)。
    pub const TRAP: Signal = Signal(5);
    /// 揃っていない番地 (Arm64 の SIGBUS)。
    pub const BUS: Signal = Signal(7);
    /// 計算の例外 (整数の割り算、x87、SSE の SIGFPE)。
    pub const FLOATING_POINT: Signal = Signal(8);
    /// SIGKILL。
    pub const KILL: Signal = Signal(9);
    /// 触れられない番地か、許されない命令 (SIGSEGV)。
    pub const SEGMENTATION: Signal = Signal(11);
    /// 読む側の無いパイプへの書き込み (SIGPIPE)。
    pub const PIPE: Signal = Signal(13);
    /// 子が終わった (SIGCHLD)。
    pub const CHILD: Signal = Signal(17);
    /// 止まったプロセスを続ける (SIGCONT)。
    pub const CONTINUE: Signal = Signal(18);
    /// 存在しないシステムコール (SIGSYS)。
    pub const SYSTEM_CALL: Signal = Signal(31);
    /// この番号からは実時間シグナルで、送った数だけ配る。
    pub const REALTIME: Signal = Signal(32);

    /// 番号 `number` のシグナル。
    ///
    /// # 契約
    /// - 拒む: 1 から 64 の他なら `None`
    /// - 後: 番号が `number` のシグナル @test(signals_are_sent_like_linux)
    ///
    /// 篩型で絞らない: 番号はどの値でも (ゲストが決める)
    #[must_use]
    pub const fn numbered(number: u32) -> Option<Signal> {
        let [low, ..] = number.to_le_bytes();
        if number <= 64 && 1 <= low && low <= 64 { Some(Signal(low)) } else { None }
    }

    /// 番号。
    #[must_use]
    #[flux_rs::spec(fn(Signal[@n]) -> u8[n])]
    pub const fn number(self) -> u8 {
        self.0
    }

    /// シグナルの並び (番号 1 が最下位) の中の、このシグナルのビット。
    pub(crate) const fn bit(self) -> u64 {
        1_u64.wrapping_shl(u32::from_le_bytes([self.0, 0, 0, 0]).wrapping_sub(1))
    }

    /// 既定の動作。
    #[must_use]
    pub const fn default_action(self) -> Default {
        match self.0 {
            17 | 18 | 23 | 28 => Default::Ignored,
            19..=22 => Default::Stops,
            _ => Default::Ends,
        }
    }
}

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
}

/// 実装しているシステムコールの、扱わない使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// 大きなページ (`MAP_HUGETLB`)。
    HugePages,
    /// メモリに留めるマッピング (`MAP_LOCKED`)。
    Locked,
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
    /// 起きるはずの無いことを限りなく待つか、届いたバイトを読まずに入力の終わりを待つ (`poll`)。
    EndlessPoll,
    /// ファイルの対応づけ (`mmap2`)。
    FileMapping,
    /// ファイルの、本物の答えを確かめていない使い方。
    File(sake_files::Case),
    /// 開くときの旗か、開いた後の旗の、扱わないもの (`O_PATH`・`O_TMPFILE`・`O_DIRECT`・`O_NOATIME`・向き 3)。
    OpenFlags,
    /// 記述子への、扱わない命令 (`fcntl`)。
    DescriptorControl,
    /// 扱わない形の `clone` (親を止めずにメモリを分け合う形、終わったときのシグナルが SIGCHLD でない形)。
    Clone,
    /// プロセスの組を指す `wait4`。
    Wait,
    /// プロセスの組を指す `kill`。
    ProcessGroup,
    /// 子がメモリを手放すのを待っている親を終わらせるシグナル。
    KillWaiter,
    /// 相手がこのプロセスだけのパイプを、限りなく待つ。
    EndlessPipe,
    /// 名前の無い所や、外へつながる記述子の状態を求める使い方 (`AT_EMPTY_PATH`)。
    EmptyPath,
    /// 名前の入れ替えか、消した名前を覆う印 (`renameat2`)。
    ExchangingRename,
    /// 他のプロセスの資源の上限 (`prlimit64`) か、実行の外のプロセスへのシグナル。
    OtherProcess,
    /// 資源の上限を替える (`prlimit64`)。
    ChangeLimit,
    /// 名前の読み書きでない命令 (`prctl`)。
    ProcessControl,
    /// 届くはずの無いシグナルを、限りなく待つ。
    EndlessSignal,
    /// 区間の番地を入れたまま、やり直せる区間を届ける (`rseq`)。
    ActiveSection,
    /// 使った CPU の時間か、他のプロセスか記述子の指す時計 (`clock_gettime`)。
    OtherClock,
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
