//! 生成した Wasm とホストの約束: 状態の置き場所、import の関数、止まった理由の番号。
//!
//! 生成した module は、ホストが用意する二つのものを import する。
//!
//! - 記憶 `env.state`: CPU の状態と受け渡しの領域 ([`STATE_BYTES`] バイト) と、つなぎの表の印
//!   ([`LINK_TAGS`])。配置は下の定数。
//! - 関数 `env.chain(remaining: i64, eip: i32) -> i32`: Next で抜けるときに末尾呼び出しする、つなぎの
//!   module ([`crate::chain`]) の関数。つないだブロックの `run` ([`LINK_SLOTS`] 欄) の表 `env.links` を
//!   import するのはつなぎの module だけである。
//! - 関数 `env.<名前>`: ゲストのメモリへのアクセスと、演算の意味 ([`Import`])。演算の意味は
//!   sake-cpu の `alu` そのもの (ホストが [`crate::helpers`] を通して呼ぶ) で、生成した
//!   コードは意味を二重に持たない。
//!
//! module は関数 `run(budget: i64) -> i32` を export する。`budget` は実行してよい命令の数で、
//! 返り値は [`Code`] の番号である。返る前に、レジスタ・EIP・フラグを記憶へ書き、自分が実行した命令の数を
//! 自分の段の欄 (基本の段は [`BASELINE_STEPS`]、最適化の段は [`OPTIMIZED_STEPS`]) へ足す (ホストは 0 に
//! してから呼ぶ)。つないだ先で段が変わっても、実行したブロックの段で数え、全ての命令の数は二つの欄の和
//! (出口ごとに一つの欄だけへ足すので、二つへ足すより生成するコードが小さい)。ブロックの終わりまで実行して (Next) 実行量が
//! 残り、次の EIP の欄につないだブロックがあれば、返らずにそのブロックの `run` を残りの実行量で
//! 末尾呼び出しする (どこまで進んでも、返るのは最後のブロックの理由と、足した命令の数)。

use sake_num::{Absent, Clamped, OrAbsent as _};

use sake_guestmem::backing::Backing;
use sake_isa::Address;
use sake_guestmem::tlb::{TLB_NEVER, TLB_WORDS};

mod slot;
mod trap;
mod x87;

pub use self::slot::{LINK_HASH, LINK_SHIFT, Linked, Slot, WIDE_LINK_HASH, WIDE_LINK_SHIFT, link_partner, link_slot};
pub use self::trap::{DIVIDE_KIND, trap_code, trap_from};
pub use self::x87::{decode_x87, encode_x87, exact_f64};

mod layout;
use self::layout::{XMM_RANGE};
pub use self::layout::{REGS, EIP, FLAGS, FS_BASE, GS_BASE, BASELINE_STEPS, TRAP_KIND, TRAP_VALUE, SCRATCH, SCRATCH_BYTES, fills, RUNNING, TLB_BASE, REGION_BASE, OPTIMIZED_STEPS, LAZY_OP, LAZY_A, LAZY_B, MXCSR, XMM, X87, X87_TOP, X87_EMPTY, X87_STATUS, X87_CONTROL, X87_IP, X87_C1, X87_C1_A, X87_C1_B, X87_F64, STATE_BYTES, STATE_LEN, INTEGER_LEN, SIMD_LEN, X87_LEN};
mod codes;
pub use self::codes::{width_code, shift_code, cond_code, muldiv_code, divide_code};
pub(crate) use self::codes::{width_from, shift_from, cond_from, muldiv_from, divide_from};
mod transfer;
use self::transfer::{word_at, long_at};
pub use self::transfer::{encode, encode_simd, flags, Returned, decode, decode_simd};
mod span;
pub use self::span::{Span, Watch, Running};

/// 一度の `run` の呼び出しの指定: 実行してよい命令の数と、呼び出しの前後に写す状態の記憶の範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// `run(budget)` に渡す、実行してよい命令の数。
    pub budget: u64,
    /// 呼び出しの前後に写す範囲。
    pub sync: Sync,
}

/// 状態の記憶のどこまでを呼び出しの前後に写すか。整数の部分 ([`INTEGER_LEN`] バイト: [`encode`]・[`decode`]) は常に写す。
/// XMM と MXCSR を読み書きするブロックを置いたことが無ければ、呼び出しの間に XMM も MXCSR も変わらないので写さない。x87 も同じ
/// (SSE や x87 を使わないプログラムの呼び出しの費用を増やさない)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sync {
    /// MXCSR と XMM の [`SIMD_LEN`] バイトも写す ([`encode_simd`]・[`decode_simd`])。
    pub simd: bool,
    /// x87 の [`X87_LEN`] バイトも写す ([`encode_x87`]・[`decode_x87`])。
    pub x87: bool,
}

impl Sync {
    /// 整数の部分だけ。
    pub const INTEGER: Sync = Sync { simd: false, x87: false };

    /// 作用 `effects` のブロックが要る範囲。
    ///
    /// # 契約
    /// - 後: XMM か MXCSR に触れる作用があれば simd、x87 の作用があれば x87 @test(the_compiler_and_both_runtime_paths_emit_the_same_block)
    #[must_use]
    pub fn of(effects: &[sake_ssa::ir::Effect]) -> Sync {
        Sync { simd: effects.iter().any(|effect| effect.touches_xmm()), x87: effects.iter().any(|effect| effect.touches_x87()) }
    }

    /// 二つの範囲を合わせたもの。
    ///
    /// # 契約
    /// - 後: どちらかが写す部分を写す範囲 @test(the_compiler_and_both_runtime_paths_emit_the_same_block)
    #[must_use]
    pub const fn with(self, other: Sync) -> Sync {
        Sync { simd: self.simd || other.simd, x87: self.x87 || other.x87 }
    }
}

/// XMM レジスタ `xmm` の 32 ビットの欄 `lane` の状態の記憶の位置。
///
/// # 契約
/// - 後: XMM + 16 × (`xmm` mod 8) + 4 × (`lane` mod 4) @test(every_run_matches_the_reference_from_cold_to_optimized)
#[must_use]
pub(crate) fn xmm_lane(xmm: u8, lane: u8) -> u32 {
    XMM.saturating_add(u32::from(xmm & 7).saturating_mul(16)).saturating_add(u32::from(lane & 3).saturating_mul(4))
}

/// つなぎの表 (`env.links`、funcref の表) の欄の数。
///
/// 欄は隣り合う二つ ([`link_slot`] と [`link_partner`]) で一つの組になる (二つの道を持つ組の連想)。ブロックは抜ける
/// EIP の欄か、その相方の欄に関数があり、その欄の印 ([`LINK_TAGS`]) が同じ EIP なら、ホストへ返らずにその関数へ移る。
/// 同じ組に落ちる二つのブロックは両方とも組に収まる。三つ以上が組を取り合うときの入れ替えの決まりは統括の
/// `Chain::claim` が持つ。
/// V8 は表を import する Instance ごとに表の大きさの分の仕事をする (ブロックが表を import していたとき、4096 欄では
/// ブロックの読み込みの時間が 4〜9 倍になった)。今は表を import するのはつなぎの module 一つだけなので、欄を多くしても
/// 読み込みは重くならない。256 欄では実ゲームの数百のブロックが欄を取り合い、入るたびにつなぎ直していた
/// (docs/measurements.md「つなぎを実行をまたいで残す」)。
pub const LINK_SLOTS: u32 = 4096;
/// つなぎの表の欄ごとの印 (欄に置いたブロックの先頭の EIP、4 バイトずつ) の位置。状態の記憶の中。
pub const LINK_TAGS: u32 = 1024;
/// 何も載っていない表 (どの語も [`TLB_NEVER`])。表を持たないメモリで、ブロックの全てのアクセスを
/// 遅い経路へ回す。
pub static NEVER_TABLE: [u32; TLB_WORDS] = [TLB_NEVER; TLB_WORDS];

/// 呼び出しごとに状態の記憶へ書く、`env.guest` の中の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bases {
    /// 速い経路の表の先頭 ([`TLB_BASE`])。
    pub tlb: u32,
    /// 領域の先頭 ([`REGION_BASE`])。
    pub region: u32,
}

/// `run` が返る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Code {
    /// 実行量を使い切った。EIP は次に実行する命令。
    Budget,
    /// ブロックの終わりまで実行した。EIP は次に実行する命令。
    Next,
    /// メモリのアクセスが失敗した。状態はその命令の前のまま。失敗の中身はホストが覚えている。
    Fault,
    /// トラップ。種類と値は [`TRAP_KIND`]・[`TRAP_VALUE`]。
    Trap,
    /// 参照実行器が次の一命令を実行する: ブロックに入ったとき TF が立っていた (何もせずに返る)か、
    /// ブロックの最後の命令が x87 の命令 (その前まで実行して返る)。EIP はその命令。
    Interpret,
    /// 周の入口で返る: 残りの実行量が周の命令の数より少ない。状態と命令の数はその周の入口のまま。
    /// 参照実行器が実行量の中で翻訳と同じ区切りまで実行する。最適化の段だけが返す ([`crate::tier`])。
    Short,
}

impl Code {
    /// 全ての理由。番号の順。
    pub const ALL: [Code; 6] = [Code::Budget, Code::Next, Code::Fault, Code::Trap, Code::Interpret, Code::Short];

    /// 計測器へ伝える、ブロックが返った理由。
    ///
    /// # 契約
    /// - 後: 同じ名前の sake_meter::BlockExit (理由ごとに違う) @test(every_code_has_its_own_block_exit)
    #[must_use]
    pub const fn exit(self) -> sake_meter::BlockExit {
        match self {
            Code::Budget => sake_meter::BlockExit::Budget,
            Code::Next => sake_meter::BlockExit::Next,
            Code::Fault => sake_meter::BlockExit::Fault,
            Code::Trap => sake_meter::BlockExit::Trap,
            Code::Interpret => sake_meter::BlockExit::Interpret,
            Code::Short => sake_meter::BlockExit::Short,
        }
    }

    /// 番号。
    ///
    /// # 契約
    /// - 後: 返る理由の番号 (ALL の並びの位置 0 から 5) @flux @test(every_run_matches_the_reference_from_cold_to_optimized)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> i32{v: 0 <= v && v < 6})]
    pub const fn number(self) -> i32 {
        match self {
            Code::Budget => 0,
            Code::Next => 1,
            Code::Fault => 2,
            Code::Trap => 3,
            Code::Interpret => 4,
            Code::Short => 5,
        }
    }

    /// 番号から戻す。
    ///
    /// # 契約
    /// - 拒む: どの理由の番号でもなければ `None`
    /// - 後: 番号 `number` の理由 (number の逆) @test(every_run_matches_the_reference_from_cold_to_optimized)
    #[must_use]
    pub fn from_number(number: i32) -> Option<Code> {
        Code::ALL.into_iter().find(|code| code.number() == number)
    }
}

/// `store` の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stored {
    /// 書いた。
    Done,
    /// 書けなかった (状態はその命令の前のまま。失敗の中身はホストが覚えている)。
    Fault,
    /// 書いたが、実行中のブロックの命令のバイトを変えた。生成したコードはその命令を終えた所で
    /// Next で返り、続きは書き換えた後のバイトから翻訳し直す。
    Code,
}

impl Stored {
    /// 全ての結果。番号の順。
    pub const ALL: [Stored; 3] = [Stored::Done, Stored::Fault, Stored::Code];

    /// 番号。
    ///
    /// # 契約
    /// - 後: 結果の番号 (Done 0、Fault 1、Code 2) @flux @test(exports_every_import_with_its_type)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> i32{v: 0 <= v && v < 3})]
    pub const fn number(self) -> i32 {
        match self {
            Stored::Done => 0,
            Stored::Fault => 1,
            Stored::Code => 2,
        }
    }

    /// ホストが `addr` から `len` バイトを `bus` へ書いた結果 `written` を、実行中のブロック
    /// `code` に照らして `store` の結果にする。書いた所がブロックの命令と重なるか、ブロックの頁の
    /// 世代が変わった (同じ実体を別のアドレスから書いた) なら [`Stored::Code`]。
    ///
    /// # 契約
    /// - 後: 書き込みの結果 `written` を store の結果にする: 失敗なら Fault、書いた所がブロックの命令と重なるか頁の世代が変わったなら Code、それ以外は Done @test(a_write_through_an_alias_rewrites_the_running_block) @test(a_block_that_rewrites_its_own_next_instruction_runs_the_new_instruction)
    #[must_use]
    pub fn of<E, A: Address, P: Copy, B: Backing<A, P> + ?Sized>(written: &Result<(), E>, addr: A, len: u32, code: Running<A, P>, bus: &B) -> Stored {
        match written {
            Err(_) => Stored::Fault,
            Ok(()) if code.span.overlaps(addr, len) || code.watch.changed(bus) => Stored::Code,
            Ok(()) => Stored::Done,
        }
    }
}

/// import する関数。引数と結果は全て i32 である。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Import {
    /// `load(addr, len) -> status`: `addr` から `len` バイトを受け渡しの領域へ読む。0 で成功、1 で失敗。
    Load,
    /// `store(addr, len) -> status`: 受け渡しの領域の `len` バイトを `addr` へ書く。status は
    /// [`Stored`] の番号。
    Store,
    /// `add(width, a, b, carry) -> (result, mask, value)`。
    Add,
    /// `sub(width, a, b, borrow) -> (result, mask, value)`。
    Sub,
    /// `logic(width, result) -> (result, mask, value)`。
    Logic,
    /// `inc(width, a) -> (result, mask, value)`。
    Inc,
    /// `dec(width, a) -> (result, mask, value)`。
    Dec,
    /// `neg(width, a) -> (result, mask, value)`。
    Neg,
    /// `shift(op, width, a, count, flags) -> (result, mask, value)`。
    Shift,
    /// `double_shift(left, width, a, b, count) -> (result, mask, value)`。
    DoubleShift,
    /// `muldiv(op, width, low, high, src) -> (status, low, high, mask, value)`。status は [`divide_code`]。
    MulDiv,
    /// `imul_truncating(width, a, b) -> (result, mask, value)`。
    ImulTruncating,
    /// `bit_scan(reverse, width, a) -> (found, index, mask, value)`。
    BitScan,
    /// `bit_test(bit) -> (mask, value)`。
    BitTest,
    /// `cond(code, flags) -> holds`。
    Cond,
    /// `popped(flags, value) -> flags` (POPFD)。
    Popped,
    /// `pushed(flags) -> value` (PUSHFD)。
    Pushed,
}

impl Import {
    /// 全ての関数。関数の番号の順。
    pub const ALL: [Import; 17] = [
        Import::Load,
        Import::Store,
        Import::Add,
        Import::Sub,
        Import::Logic,
        Import::Inc,
        Import::Dec,
        Import::Neg,
        Import::Shift,
        Import::DoubleShift,
        Import::MulDiv,
        Import::ImulTruncating,
        Import::BitScan,
        Import::BitTest,
        Import::Cond,
        Import::Popped,
        Import::Pushed,
    ];

    /// import の名前。
    ///
    /// # 契約
    /// - 後: import の名前 (`env` の中の名前。全て違う) @test(exports_every_import_with_its_type)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Import::Load => "load",
            Import::Store => "store",
            Import::Add => "add",
            Import::Sub => "sub",
            Import::Logic => "logic",
            Import::Inc => "inc",
            Import::Dec => "dec",
            Import::Neg => "neg",
            Import::Shift => "shift",
            Import::DoubleShift => "double_shift",
            Import::MulDiv => "muldiv",
            Import::ImulTruncating => "imul_truncating",
            Import::BitScan => "bit_scan",
            Import::BitTest => "bit_test",
            Import::Cond => "cond",
            Import::Popped => "popped",
            Import::Pushed => "pushed",
        }
    }

    /// 引数の数と結果の数。
    ///
    /// # 契約
    /// - 後: (引数の数, 結果の数)。どちらも i32 @test(exports_every_import_with_its_type)
    #[must_use]
    pub const fn arity(self) -> (u8, u8) {
        match self {
            Import::Load | Import::Store | Import::Cond | Import::Popped => (2, 1),
            Import::Pushed => (1, 1),
            Import::Add | Import::Sub => (4, 3),
            Import::Logic | Import::Inc | Import::Dec | Import::Neg => (2, 3),
            Import::Shift | Import::DoubleShift => (5, 3),
            Import::MulDiv => (5, 5),
            Import::ImulTruncating => (3, 3),
            Import::BitScan => (3, 4),
            Import::BitTest => (1, 2),
        }
    }

    /// 関数の番号 (import は関数の番号の先頭に並ぶ)。
    ///
    /// # 契約
    /// - 後: 関数の番号 (ALL の並びの位置) @test(exports_every_import_with_its_type)
    #[must_use]
    pub fn index(self) -> u32 {
        let at = Import::ALL.iter().position(|import| *import == self).absent(Absent::NotFound, 0);
        u32::clamped(at)
    }
}
