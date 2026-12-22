//! 実行の終わり方。ゲストの結果、対応範囲の外、資源の上限、ホストの失敗、ランタイム内部の障害を一つの値へ潰さない。

use kome::Resource;
use sake::end::Broken;
use sake::host::StorageError;

use crate::elf;

/// プロセスを終わらせるシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// 不正な命令。
    IllegalInstruction,
    /// ブレークポイントか単一ステップ。
    Trap,
    /// 計算の例外 (整数の割り算、x87、SSE)。
    FloatingPoint,
    /// 触れられない番地か、許されない命令。
    Segmentation,
}

/// このランタイムの対応範囲に無いもの。ゲストの誤りではない。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// 参照実行器が扱わない命令。
    Instruction {
        /// 命令のアドレス。
        eip: u32,
        /// 命令の先頭から読めたバイト列。
        bytes: Vec<u8>,
    },
    /// 番地の全てを同じに読み書きできないセグメントを、セグメントレジスタへ読み込んだ。
    Segment {
        /// 命令のアドレス。
        eip: u32,
        /// セレクタ。
        selector: u16,
    },
    /// 命令の失敗を、ゲストの関数が処理する。
    Handler {
        /// 命令のアドレス。
        eip: u32,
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
    /// 他のプロセスの資源の上限 (`prlimit64`)。
    OtherProcess,
    /// 資源の上限を替える (`prlimit64`)。
    ChangeLimit,
    /// 名前の読み書きでない命令 (`prctl`)。
    ProcessControl,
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
    /// 実行量の上限に達した。
    StepLimit,
    /// ホストが実行を止めた。
    Halted,
    /// ゲストの結果へ対応づけていない場所で、資源の上限に達した。
    Limit(Resource),
    /// ホストが、ゲストの結果へ対応づけられない失敗を返した。
    Host(StorageError),
    /// ランタイム内部の障害。
    Broken(Broken),
}

impl From<kome::Error> for End {
    fn from(error: kome::Error) -> End {
        match error {
            kome::Error::Exhausted(resource) => End::Limit(resource),
            kome::Error::Stale(_) | kome::Error::Refused(_) | kome::Error::Foreign | kome::Error::Broken(_) => End::Broken(Broken::Kernel(error)),
        }
    }
}

/// # 契約
/// - 後: 内部の状態の誤り `what` で実行を止める `End`
pub(crate) const fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}
