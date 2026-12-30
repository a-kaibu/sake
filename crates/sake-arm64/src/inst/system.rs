//! システムの命令。

use crate::state::Gpr;

/// EL0 で読めるシステムレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemRegister {
    /// 条件フラグ。
    Nzcv,
    /// 浮動小数点の動きの決め方 (FPCR)。
    FloatControl,
    /// 浮動小数点の例外の積み重ね (FPSR)。
    FloatStatus,
    /// 利用者のコードが読み書きするスレッドの基底。
    Tpidr,
    /// OS だけが書くスレッドの基底。
    TpidrRo,
    /// キャッシュの形。
    CacheType,
    /// DC ZVA の大きさ。
    ZeroBlock,
    /// 時計の一秒あたりの刻み。
    CounterFrequency,
    /// 時計の値。
    Counter,
}

/// EL0 で書けるシステムレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WritableRegister {
    /// 条件フラグ。
    Nzcv,
    /// 浮動小数点の動きの決め方 (FPCR)。
    FloatControl,
    /// 浮動小数点の例外の積み重ね (FPSR)。
    FloatStatus,
    /// スレッドの基底。
    Tpidr,
}

/// 順序の壁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Barrier {
    /// 前後の読み書きの順序を守る (DMB)。
    Memory,
    /// 前の読み書きの完了を待つ (DSB)。
    Synchronization,
    /// 後の命令を読み直す (ISB)。
    Instruction,
}

/// データのキャッシュの操作。利用者のコードから見える値は変わらず、読めない番地で失敗する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataCache {
    /// 全ての観測者に見える所まで書き戻す (DC CVAC)。
    Clean,
    /// 命令の読み出しに見える所まで書き戻す (DC CVAU)。
    CleanForCode,
    /// 書き戻して捨てる (DC CIVAC)。
    CleanInvalidate,
}

/// システムの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum System {
    /// 状態を変えない知らせ (NOP・YIELD・WFE・先読みなど)。
    Hint(Hint),
    /// 順序の壁。
    Barrier(Barrier),
    /// 排他の印を消す (CLREX)。
    ClearExclusive,
    /// システムレジスタを読む (MRS)。
    Read {
        /// 書き込み先。
        rt: Gpr,
        /// レジスタ。
        reg: SystemRegister,
    },
    /// システムレジスタへ書く (MSR)。
    Write {
        /// 値。
        rt: Gpr,
        /// レジスタ。
        reg: WritableRegister,
    },
    /// `rt` の番地を含む 64 バイトの塊を 0 にする (DC ZVA)。
    ZeroBlock(Gpr),
    /// データのキャッシュの操作。
    DataCache {
        /// 操作。
        op: DataCache,
        /// 番地。
        rt: Gpr,
    },
    /// `rt` の番地を含む行の命令を、次からメモリから読み直す (IC IVAU)。
    InvalidateCode(Gpr),
}

/// 状態を変えない知らせ。実行を譲るかどうかは、実行の統括が決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hint {
    /// 何もしない (この CPU に無い機能の知らせも、番号の約束によりこれになる)。
    Nop,
    /// 他のスレッドへ譲ってよい (YIELD)。
    Yield,
    /// 他の CPU からの知らせを待ってよい (WFE)。
    WaitForEvent,
    /// 割り込みを待ってよい (WFI)。
    WaitForInterrupt,
    /// 他の CPU へ知らせる (SEV)。
    SendEvent,
    /// 自分へ知らせる (SEVL)。
    SendEventLocal,
    /// 先に読んでおく (PRFM)。
    Prefetch,
}
