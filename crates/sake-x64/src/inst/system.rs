//! 記述子の表とシステムのレジスタを調べる、利用者のコードに見える命令。値は OS が決めるので、参照実行器は命令の前の状態の
//! まま [`crate::exec::Exit::System`] で止まる。

use super::{MemRef, Place};
use crate::state::{Reg, Width};

/// SGDT・SIDT が書く表のレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableRegister {
    /// GDTR (SGDT)。
    Global,
    /// IDTR (SIDT)。
    Interrupt,
}

/// SLDT・STR・SMSW が書くレジスタ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemRegister {
    /// LDTR (SLDT)。
    LocalTable,
    /// TR (STR)。
    Task,
    /// CR0 の下の部分 (SMSW)。
    MachineStatus,
}

/// セレクタの記述子を調べる命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DescriptorQuery {
    /// LAR: アクセス権。
    Access,
    /// LSL: 限界。
    Limit,
    /// VERR: 読めるか。
    Readable,
    /// VERW: 書けるか。
    Writable,
}

/// SLDT・STR・SMSW の書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemDestination {
    /// レジスタ (命令の幅の分を書く)。
    Register(Reg),
    /// メモリ (16 ビットを書く)。
    Memory(MemRef),
}

/// システムの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SystemOp {
    /// SGDT・SIDT: 限界 2 バイトと基底 8 バイトを書く。
    StoreTable {
        /// 表のレジスタ。
        table: TableRegister,
        /// 書くメモリ。
        dst: MemRef,
    },
    /// SLDT・STR・SMSW: レジスタへは幅 `width`、メモリへは 16 ビットを書く。
    StoreRegister {
        /// 読むレジスタ。
        register: SystemRegister,
        /// レジスタへ書くときの幅。
        width: Width,
        /// 書く場所。
        dst: SystemDestination,
    },
    /// LAR・LSL・VERR・VERW: 許せば ZF を立て、LAR と LSL は値を `dst` へ書く。
    Query {
        /// 調べること。
        query: DescriptorQuery,
        /// `dst` へ書く幅。
        width: Width,
        /// LAR・LSL が値を書くレジスタ (VERR・VERW は使わない)。
        dst: Reg,
        /// 16 ビットのセレクタを読む場所。
        selector: Place,
    },
}
