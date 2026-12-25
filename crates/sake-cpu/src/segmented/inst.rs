//! セグメントのある命令の意味定義。
//!
//! 幅やセグメントで形の変わらない命令は、平らな実行器の [`Op`] をそのまま持つ ([`SegOp::Flat`])。そのメモリの
//! オペランドの番地は、命令のセグメント ([`SegInst::segment`]) の中の位置である。

use crate::alu::{Bcd, Cond};
use crate::inst::{AddrSize, LoopKind, MemRef, Op, Place, Rep, StrOp, Target, Value};
use crate::state::{RegRef, Width};

use super::SegReg;

/// 入出力の口の番号の出どころ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    /// 即値 (0 から 255)。
    Imm(u8),
    /// DX。
    Dx,
}

/// セグメントをまたぐ分岐先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FarTarget {
    /// 命令の中のセレクターと位置。
    Direct {
        /// セレクター。
        selector: u16,
        /// 位置。
        offset: u32,
    },
    /// メモリの位置とセレクター (位置が先)。
    Indirect(MemRef),
}

/// 一つの命令。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SegOp {
    /// 平らな実行器と同じ意味の命令。スタック・分岐・文字列の命令は、ここへは入らない (下の形で持つ)。
    Flat(Op),
    /// 10 進の補正。
    Bcd(Bcd),
    /// AL を CF で埋める (SALC、公開の説明書に無い番号 D6)。
    Salc,
    /// 文字列命令。読む側のセグメントは命令のセグメント、書く側 (DI) は ES に決まっている。
    Str {
        /// 種類。
        op: StrOp,
        /// 幅。
        width: Width,
        /// 繰り返し。
        rep: Rep,
        /// 番地の幅。
        addr: AddrSize,
    },
    /// 口から `ES:[DI]` へ (INS)。
    InStr {
        /// 幅。
        width: Width,
        /// 繰り返すか。
        repeated: bool,
        /// 番地の幅。
        addr: AddrSize,
    },
    /// `[SI]` から口へ (OUTS)。
    OutStr {
        /// 幅。
        width: Width,
        /// 繰り返すか。
        repeated: bool,
        /// 番地の幅。
        addr: AddrSize,
    },
    /// 口から累算器へ。
    In {
        /// 幅。
        width: Width,
        /// 口。
        port: Port,
    },
    /// 累算器から口へ。
    Out {
        /// 幅。
        width: Width,
        /// 口。
        port: Port,
    },
    /// 値を積む。
    Push {
        /// 幅。
        width: Width,
        /// 値。
        src: Value,
    },
    /// 値を下ろす。
    Pop {
        /// 幅。
        width: Width,
        /// 宛先。
        dst: Place,
    },
    /// セグメントのレジスタを積む。
    PushSeg {
        /// 幅。
        width: Width,
        /// レジスタ。
        reg: SegReg,
    },
    /// セグメントのレジスタへ下ろす。
    PopSeg {
        /// 幅。
        width: Width,
        /// レジスタ (CS ではない)。
        reg: SegReg,
    },
    /// 8 つの汎用レジスタを積む。
    PushAll {
        /// 幅。
        width: Width,
    },
    /// 8 つの汎用レジスタを下ろす (SP は捨てる)。
    PopAll {
        /// 幅。
        width: Width,
    },
    /// フラグを積む。
    PushFlags {
        /// 幅。
        width: Width,
    },
    /// フラグを下ろす。
    PopFlags {
        /// 幅。
        width: Width,
    },
    /// 関数の枠を作る。
    Enter {
        /// 幅。
        width: Width,
        /// 局所変数のバイト数。
        size: u16,
        /// 入れ子の深さ (0 から 31)。
        level: u8,
    },
    /// 関数の枠を捨てる。
    Leave {
        /// 幅。
        width: Width,
    },
    /// セグメントのレジスタの値を移す。
    StoreSeg {
        /// 宛先がレジスタのときの幅 (メモリへは常に 16 ビット)。
        width: Width,
        /// 宛先。
        dst: Place,
        /// レジスタ。
        reg: SegReg,
    },
    /// セグメントのレジスタへ値を入れる。
    LoadSeg {
        /// レジスタ (CS ではない)。
        reg: SegReg,
        /// 値 (16 ビット)。
        src: Place,
    },
    /// 遠いポインタを読む (LDS・LES・LFS・LGS・LSS)。
    LoadFar {
        /// 位置の幅。
        width: Width,
        /// セレクターを入れるレジスタ。
        reg: SegReg,
        /// 位置を入れるレジスタ。
        dst: RegRef,
        /// 遠いポインタの場所。
        mem: MemRef,
    },
    /// 条件つき分岐。
    Jcc {
        /// 条件。
        cond: Cond,
        /// 分岐先の位置。
        target: u32,
    },
    /// CX を数える分岐。
    Loop {
        /// 種類。
        kind: LoopKind,
        /// 分岐先の位置。
        target: u32,
        /// 番地の幅 (数えるのが CX か ECX か)。
        addr: AddrSize,
    },
    /// 同じセグメントの中の分岐。
    Jmp {
        /// 位置の幅。
        width: Width,
        /// 分岐先の位置。
        target: Target,
    },
    /// 同じセグメントの中の呼び出し。
    Call {
        /// 位置の幅。
        width: Width,
        /// 呼び出し先の位置。
        target: Target,
    },
    /// 同じセグメントの中の復帰。その後 `pop` バイトの引数を捨てる。
    Ret {
        /// 位置の幅。
        width: Width,
        /// 捨てるバイト数。
        pop: u16,
    },
    /// セグメントをまたぐ分岐。
    JmpFar {
        /// 位置の幅。
        width: Width,
        /// 分岐先。
        target: FarTarget,
    },
    /// セグメントをまたぐ呼び出し。
    CallFar {
        /// 位置の幅。
        width: Width,
        /// 呼び出し先。
        target: FarTarget,
    },
    /// セグメントをまたぐ復帰。その後 `pop` バイトの引数を捨てる。
    RetFar {
        /// 位置の幅。
        width: Width,
        /// 捨てるバイト数。
        pop: u16,
    },
    /// 割り込みからの復帰。
    Iret {
        /// 幅。
        width: Width,
    },
    /// 添字が範囲の中か確かめる。
    Bound {
        /// 幅。
        width: Width,
        /// 添字 (符号つき)。
        index: RegRef,
        /// 下限と上限の場所。
        mem: MemRef,
    },
    /// ソフトウェア割り込み (INT n・INT3・INT1)。
    Int(u8),
    /// OF = 1 なら割り込み 4。
    Into,
    /// 割り込みを禁じる。
    Cli,
    /// 割り込みを許す (次の命令の後から)。
    Sti,
    /// 割り込みが来るまで止まる。
    Hlt,
    /// タスクを替えた印 (CR0 の TS) を消す。この CPU は TS を立てないので、特権を確かめるだけになる。
    Clts,
}

/// 解読した命令。
#[flux_rs::refined_by(len: int)]
#[flux_rs::invariant(1 <= len && len <= 15)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SegInst {
    /// 命令のバイト数 (1 から 15)。
    #[flux_rs::field(u8[len])]
    pub len: u8,
    /// メモリのオペランドのセグメント。接頭辞があればそれ、無ければ BP・SP を基底にする番地は SS、他は DS。
    pub segment: SegReg,
    /// 命令。
    pub op: SegOp,
    /// 不可分か。
    pub atomicity: crate::inst::Atomicity,
}
