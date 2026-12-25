//! 実行の終わり方。ゲストの結果、対応範囲の外、資源の上限、ホストの失敗、ランタイム内部の障害を一つの値へ潰さない。

use sake_core::end::Broken;
use sake_core::host::StorageError;
use sake_macho::Refusal;
use sake_process::abort::Abort;

/// プロセスを終わらせるシグナル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Signal {
    /// 不正な命令 (SIGILL)。
    IllegalInstruction,
    /// ブレークポイントか単一ステップ (SIGTRAP)。
    Trap,
    /// 計算の例外 (SIGFPE)。
    FloatingPoint,
    /// 始められなかった (SIGKILL)。
    Kill,
    /// 番地はあるが、許されていない (SIGBUS)。
    Bus,
    /// 何も無い番地か、許されない命令 (SIGSEGV)。
    Segmentation,
}

impl Signal {
    /// macOS での番号。
    ///
    /// # 契約
    /// - 後: 番号 @test(every_file_ends_as_on_macos)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u8{v: 0 < v && v < 32})]
    pub const fn number(self) -> u8 {
        match self {
            Signal::IllegalInstruction => 4,
            Signal::Trap => 5,
            Signal::FloatingPoint => 8,
            Signal::Kill => 9,
            Signal::Bus => 10,
            Signal::Segmentation => 11,
        }
    }
}

/// 答えを本物で確かめていない、システムコールの使い方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Case {
    /// ファイルの層が確かめていない使い方。
    Files(sake_files::Case),
    /// 触れられない番地の引数。
    Address,
    /// 知らない旗。
    Flags,
    /// 知らない命令 (fcntl)。
    Command,
    /// 標準入力から読む。
    StandardInput,
    /// 引数で番号を渡す形 (syscall) の、レジスタに入らない六つめの引数。
    SixthArgument,
    /// 使えない最初の番地 (page zero) への操作。
    PageZero,
    /// 4 GiB より下の番地の対応づけ。
    LowAddress,
    /// ページにコードの署名を付ける権限の旗。
    Signing,
    /// 実行ファイルとスタックの、ファイルの決めた上限に依る権限の変更。
    MaximumProtection,
}

/// このランタイムの対応範囲に無いもの。ゲストの誤りではない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unsupported {
    /// 参照実行器が扱わない命令。
    Instruction(sake_x64::exec::Unsupported),
    /// 実装していないシステムコール。値は RAX の下の 32 ビット (種類と番号)。
    Call(u32),
    /// システムコールの番号と、確かめていない使い方。
    Use(u32, Case),
    /// 利用者の割り込みの口 (0x80 から 0x83)。
    Interrupt(u8),
    /// 動的リンカで始まる実行ファイル。
    Linker,
    /// スタックの場所に範囲を持つ実行ファイル。
    StackTaken,
}

/// 実行の終わり方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    /// プロセスが自分で終わった。値は親から見える終了コード。
    Exited(u8),
    /// シグナルで終わった。
    Signaled(Signal),
    /// 実行ファイルを始められない。
    Refused(Refusal),
    /// 引数と環境が大きすぎる (E2BIG)。
    ArgumentsTooLong,
    /// 対応範囲に無いものに当たった。
    Unsupported(Unsupported),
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
    End::Aborted(fault(what))
}

pub(crate) const fn fault(what: &'static str) -> Abort {
    Abort::Broken(Broken::State(what))
}
