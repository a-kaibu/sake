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

use sake_cpu::alu::{Cond, DivideError, Shift};
use sake_cpu::inst::MulDiv;
use sake_cpu::Width;

use sake_guestmem::backing::Backing;
use sake_guestmem::backing::{Generation, MapId};
use sake_guestmem::Page;
use sake_isa::Address;
use sake_guestmem::tlb::{TLB_NEVER, TLB_WORDS};

mod slot;
mod trap;
mod x87;

pub use self::slot::{LINK_HASH, LINK_SHIFT, Linked, Slot, WIDE_LINK_HASH, WIDE_LINK_SHIFT, link_partner, link_slot};
pub use self::trap::{DIVIDE_KIND, trap_code, trap_from};
pub use self::x87::{decode_x87, encode_x87, exact_f64};

/// 汎用レジスタ 8 つ (`Reg::ALL` の順、4 バイトずつ)。
pub const REGS: u32 = 0;
/// EIP。
pub const EIP: u32 = 32;
/// EFLAGS。
pub const FLAGS: u32 = 36;
/// FS の基底。
pub const FS_BASE: u32 = 40;
/// GS の基底。
pub const GS_BASE: u32 = 44;
/// 基本の段のブロックが実行した命令の数 (8 バイト)。
pub const BASELINE_STEPS: u32 = 48;
/// トラップの種類 ([`trap_code`])。
pub const TRAP_KIND: u32 = 56;
/// トラップの付随の値。
pub const TRAP_VALUE: u32 = 60;
/// メモリとの受け渡しの領域 ([`SCRATCH_BYTES`] バイト)。
pub const SCRATCH: u32 = 64;
/// 受け渡しの領域の大きさ (PUSHAD・POPAD の 32 バイト)。
pub const SCRATCH_BYTES: u32 = 32;

/// 遅い経路で答えた後に、その頁を速い経路の表に載せるアクセスの長さ: ブロックが速い経路で引く長さ (1・2・4 バイトと、
/// SSE と x87 の 8・10・16 バイト、128 ビットのレジスタ二つの 32 バイト)。他の長さ (実行器が import で読み書きする列など) は速い経路から外れて来たのではない。
///
/// # 契約
/// - 後: 1・2・4・8・10・16・32 なら真 @test(an_sse_loop_over_data_takes_the_fast_path)
#[must_use]
///
/// 篩型で絞らない: 長さはどの値でも (1・2・4・8・10・16・32 かを返すだけ)
#[flux_rs::spec(fn(usize) -> bool)]
pub const fn fills(len: usize) -> bool {
    matches!(len, 1 | 2 | 4 | 8 | 10 | 16 | 32)
}
// 直に読み書きする長さは全て表に載る (載らない長さは毎回遅い経路を通る)。
const _: () = {
    use sake_ssa::ir::Span;
    assert!(matches!((Span::Eight.bytes(), Span::Ten.bytes(), Span::Sixteen.bytes()), (8, 10, 16)) && fills(8) && fills(10) && fills(16), "まとめて読み書きする長さが表に載らない");
};
/// いま走っているブロックの先頭の EIP。ブロックは入口で書く。つないだブロックへ移った後の書き込みは、
/// ホストがこの値で実行中のブロックの命令を引いて照らす ([`Stored::of`])。
pub const RUNNING: u32 = 96;
const _: () = assert!(RUNNING == SCRATCH + SCRATCH_BYTES, "受け渡しの領域のすぐ後");
/// 速い経路の表 ([`sake_guestmem::tlb::TLB_SLOTS`] 項目) の先頭の、`env.guest` の中の番地。ホストが呼び出しごとに書く
/// ([`Bases`])。
pub const TLB_BASE: u32 = 100;
/// ゲストのメモリの領域の先頭の、`env.guest` の中の番地。ホストが呼び出しごとに書く ([`Bases`])。
pub const REGION_BASE: u32 = 104;
const _: () = assert!(TLB_BASE == RUNNING + 4 && REGION_BASE == TLB_BASE + 4, "RUNNING の後に並べる");
/// 最適化の段のブロックが実行した命令の数 (8 バイト)。ホストは 0 にしてから呼ぶ。
pub const OPTIMIZED_STEPS: u32 = 112;
const _: () = assert!(OPTIMIZED_STEPS >= REGION_BASE + 4 && OPTIMIZED_STEPS.is_multiple_of(8), "REGION_BASE の後の 8 バイトの境");
/// 遅延したフラグの演算の番号 ([`sake_ssa::ir::LazyOp::code`])。
///
/// 0 なら EFLAGS は [`FLAGS`] そのもの。
/// 0 でなければ、EFLAGS は [`FLAGS`] の演算が決めないビットと、演算 ([`LAZY_A`]・[`LAZY_B`] が引数) の
/// 状態フラグを合わせた値 ([`sake_ssa::ir::LazyOp::apply`])。最適化の段のブロックは、EFLAGS を作らずに
/// 演算と引数を置き、読むブロックが入口で作る (`env.flags`、[`crate::chain`])。ホストは [`decode`] で作る。
pub const LAZY_OP: u32 = OPTIMIZED_STEPS + 8;
/// 遅延したフラグの一つ目の引数。
pub const LAZY_A: u32 = LAZY_OP + 4;
/// 遅延したフラグの二つ目の引数。
pub const LAZY_B: u32 = LAZY_A + 4;
/// MXCSR。SSE の命令を行う最適化の段のブロックが読み、例外のフラグが変わりうる計算では参照実行器へ抜ける。
pub const MXCSR: u32 = LAZY_B + 4;
/// XMM0 (16 バイトごとに XMM0 から XMM7、欄はリトルエンディアン)。最適化の段のブロックはここを直に読み書きする。
pub const XMM: u32 = MXCSR + 12;
const _: () = assert!(XMM.is_multiple_of(16), "XMM は 16 バイトの境");
/// x87 の状態 ([`X87_LEN`] バイト)。初めに物理的なレジスタ R0 から R7 (16 バイトごとに、仮数 8 バイトと符号・指数 2 バイト。
/// [`X87_F64`] のビットが立つレジスタは初めの 8 バイトが倍精度のビット)、その後に [`X87_TOP`] から [`X87_F64`] の欄。x87 の命令を行う最適化の段のブロックがここを直に読み書きする。
pub const X87: u32 = XMM + 8 * 16;
/// TOP (下位 3 ビット)。
pub const X87_TOP: u32 = X87 + 8 * 16;
/// 空きの印 (ビット i が R(i))。
pub const X87_EMPTY: u32 = X87_TOP + 4;
/// 状態語の持つビット (例外・SF・条件の符号。TOP・ES・B は除く。C1 は [`X87_C1`] が 0 のときだけ意味がある)。
pub const X87_STATUS: u32 = X87_EMPTY + 4;
/// 制御語。
pub const X87_CONTROL: u32 = X87_STATUS + 4;
/// FIP。
pub const X87_IP: u32 = X87_CONTROL + 4;
/// 遅延した C1 の演算の番号 ([`sake_cpu::fpu::LazyC1::code`])。
///
/// 0 なら C1 は [`X87_STATUS`] のビット。0 でなければ、C1 は
/// 演算を [`X87_C1_A`]・[`X87_C1_B`] (倍精度のビット) に施した参照実行器の丸めが切り上げたか ([`sake_cpu::fpu::LazyC1::up`])。
/// 最適化の段のブロックは C1 を作らずに演算と値を置き、ホストが [`decode_x87`] で作る。
pub const X87_C1: u32 = X87_IP + 4;
/// 遅延した C1 の一つ目の値 (8 バイト)。
pub const X87_C1_A: u32 = X87_C1 + 4;
/// 遅延した C1 の二つ目の値 (8 バイト)。
pub const X87_C1_B: u32 = X87_C1_A + 8;
const _: () = assert!(X87_C1_A.is_multiple_of(8), "倍精度の値は 8 バイトの境");
/// 倍精度で持つ物理的なレジスタの印 (ビット i が R(i))。
///
/// ビットが立つレジスタは、16 バイトの初めの 8 バイトが値を正確に表す倍精度のビットで、符号・指数の 2 バイトは意味を持たない。
/// 最適化の段のブロックは値を倍精度で持つので、入口と抜け道で 80 ビットの形と行き来せずに倍精度のまま読み書きする。
/// ホストは [`encode_x87`] で倍精度に正確に収まる値 (0 か倍精度の正規化数) を倍精度で置き、[`decode_x87`] で 80 ビットに戻す。
pub const X87_F64: u32 = X87_C1_B + 8;
/// 状態の記憶の大きさ。
pub const STATE_BYTES: u32 = X87_F64 + 4;
/// 状態の記憶の大きさ (ホストの配列の長さ)。
pub const STATE_LEN: usize = 444;
const _: () = assert!(STATE_BYTES == 444, "STATE_LEN と同じにする");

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
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (作用を数えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(&[sake_ssa::ir::Effect]) -> Sync)]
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

/// 整数の部分 (MXCSR の手前まで) のバイト数。
pub const INTEGER_LEN: usize = 132;
const _: () = assert!(MXCSR == 132, "INTEGER_LEN と同じにする");
/// MXCSR から x87 の手前までの SIMD の部分のバイト数。
pub const SIMD_LEN: usize = 140;
const _: () = assert!(X87 == MXCSR + 140, "SIMD_LEN と同じにする");
/// SIMD の部分の中の XMM0 から XMM7 の範囲 (128 バイト)。
const XMM_RANGE: core::ops::Range<usize> = 12..SIMD_LEN;
const _: () = assert!(XMM == MXCSR + 12 && X87 == XMM + 128, "XMM_RANGE と同じにする");
/// x87 の部分のバイト数。
pub const X87_LEN: usize = STATE_LEN - INTEGER_LEN - SIMD_LEN;
const _: () = assert!(X87_LEN == 172 && STATE_BYTES == X87 + 172, "x87 は状態の記憶の終わりまで");

/// XMM レジスタ `xmm` の 32 ビットの欄 `lane` の状態の記憶の位置。
///
/// # 契約
/// - 後: XMM + 16 × (`xmm` mod 8) + 4 × (`lane` mod 4) @test(every_run_matches_the_reference_from_cold_to_optimized)
#[must_use]
///
/// 篩型で絞らない: 番号と欄はどの値でも (下位のビットを読む。収まりはビットごとの演算の性質で Flux は追えない)
#[flux_rs::spec(fn(u8, u8) -> u32)]
pub fn xmm_lane(xmm: u8, lane: u8) -> u32 {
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
const _: () = assert!(LINK_SLOTS.is_power_of_two(), "欄の番号はハッシュの上のビット");
/// つなぎの表の欄ごとの印 (欄に置いたブロックの先頭の EIP、4 バイトずつ) の位置。状態の記憶の中。
pub const LINK_TAGS: u32 = 1024;
const _: () = assert!(LINK_TAGS >= STATE_BYTES && LINK_TAGS + LINK_SLOTS * 4 <= 65536, "印は状態の記憶の一頁に収める");

/// 64 ビットの番地のつなぎの表の欄の印 (8 バイトずつ、[`crate::wide::abi`] の状態の記憶の中) の終わり。
const _: () = assert!(LINK_TAGS + LINK_SLOTS * 8 <= 65536, "64 ビットの印も状態の記憶の一頁に収める");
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
    ///
    /// 篩型で絞らない: 番号はどの値でも (知らない番号は拒む)
    #[flux_rs::spec(fn(i32) -> Option<Code>)]
    pub fn from_number(number: i32) -> Option<Code> {
        Code::ALL.into_iter().find(|code| code.number() == number)
    }
}

/// 実行中のブロックの命令が占めるバイト (`start` から `bytes` バイト。番地の型 `A` の端で回る)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Span<A = u32> {
    /// 最初のバイト。
    pub start: A,
    /// バイト数。
    pub bytes: u32,
}

impl<A: Address> Span<A> {
    /// `addr` から `len` バイトと重なるか。
    ///
    /// # 契約
    /// - 後: `addr` から `len` バイトが、命令の占めるバイトと重なるか (番地の型の端で回る) @test(a_block_that_rewrites_its_own_next_instruction_runs_the_new_instruction)
    #[must_use]
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (端で回る距離で重なりを調べる)
    #[flux_rs::spec(fn(Self, A, u32) -> bool)]
    pub fn overlaps(self, addr: A, len: u32) -> bool {
        addr.since(self.start) < u64::from(self.bytes) || (self.bytes > 0 && self.start.since(addr) < u64::from(len))
    }
}

/// 実行中のブロックが占める頁と、翻訳したときの世代 (二頁まで)。書き込みの後に世代が変わって
/// いれば、どのアドレス (別名を含む) からの書き込みでも、ブロックの命令のバイトが変わったかも
/// しれない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Watch<P = Page> {
    first: Held<P>,
    second: Option<Held<P>>,
}

/// 頁と、翻訳したときのその頁の世代 (組にしないのは、総称の型の導いた `Clone` が組の欄で Flux を止めるため)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Held<P> {
    page: P,
    generation: Generation,
}

impl<P: Copy> Watch<P> {
    /// 頁と世代の列から作る。三頁以上なら `None` (そのブロックは置かない)。
    ///
    /// # 契約
    /// - 拒む: 頁が無いか三頁以上なら `None`
    /// - 後: 一頁か二頁の頁と翻訳したときの世代 @test(a_write_through_an_alias_rewrites_the_running_block)
    #[must_use]
    ///
    /// 篩型で絞らない: 頁の並びはどの長さでも (三つ以上は拒む)
    #[flux_rs::spec(fn(&[(P, Generation)]) -> Option<Self>)]
    pub const fn new(pages: &[(P, Generation)]) -> Option<Self> {
        match *pages {
            [(page, generation)] => Some(Watch { first: Held { page, generation }, second: None }),
            [(page, generation), (next, after)] => Some(Watch { first: Held { page, generation }, second: Some(Held { page: next, generation: after }) }),
            [] | [_, _, _, ..] => None,
        }
    }

    /// 占める頁。
    ///
    /// # 契約
    /// - 後: 占める頁 (一つ目、あれば二つ目) @test(a_write_through_an_alias_rewrites_the_running_block)
    pub fn pages(&self) -> impl Iterator<Item = P> {
        core::iter::once(self.first).chain(self.second).map(|held| held.page)
    }

    /// 占める頁と、翻訳したときのその頁の対応と保護 ([`Generation::map`])。
    ///
    /// # 契約
    /// - 後: 占める頁 (一つ目、あれば二つ目) と、翻訳したときのその頁の対応と保護 @test(a_remapped_linked_block_between_runs_runs_the_new_code)
    pub fn mappings(&self) -> impl Iterator<Item = (P, MapId)> {
        core::iter::once(self.first).chain(self.second).map(|held| (held.page, held.generation.map))
    }

    /// どれかの頁の世代が変わったか。
    ///
    /// # 契約
    /// - 後: どれかの頁の `bus` の今の世代が、翻訳したときの世代と違うか @test(a_write_through_an_alias_rewrites_the_running_block)
    #[must_use]
    pub fn changed<A, B: Backing<A, P> + ?Sized>(&self, bus: &B) -> bool {
        let moved = |held: Held<P>| bus.generation(held.page) != held.generation;
        moved(self.first) || self.second.is_some_and(moved)
    }
}

/// 実行中のブロックの命令: 占めるバイトと、占める頁の世代。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Running<A = u32, P = Page> {
    /// 命令が占めるバイト。
    pub span: Span<A>,
    /// 命令が占める頁の世代。
    pub watch: Watch<P>,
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
    ///
    /// 篩型で絞らない: 番地と長さはどの値でも (重なりを調べるだけ)
    #[flux_rs::spec(fn<E, A, P, B>(&Result<(), E>, A, u32, Running<A, P>, &B) -> Stored)]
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
    ///
    /// 篩型で絞らない: 組のそれぞれの数は組の篩型には書けない
    #[flux_rs::spec(fn(Self) -> (u8, u8))]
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
    ///
    /// 篩型で絞らない: 並びの位置は繰り返しの探索で、Flux は繰り返しの中身を追えない
    #[flux_rs::spec(fn(Self) -> u32)]
    pub fn index(self) -> u32 {
        let at = Import::ALL.iter().position(|import| *import == self).unwrap_or(0);
        u32::try_from(at).unwrap_or(0)
    }
}

/// 幅の番号 (ビット数)。
///
/// # 契約
/// - 後: 幅のビット数 (8・16・32) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Width) -> i32{v: v == 8 || v == 16 || v == 32})]
pub const fn width_code(width: Width) -> i32 {
    match width {
        Width::W8 => 8,
        Width::W16 => 16,
        Width::W32 => 32,
    }
}

/// 幅の番号から戻す。
///
/// # 契約
/// - 拒む: 8・16・32 でなければ `None`
/// - 後: ビット数 `code` の幅 (width_code の逆) @test(arith_matches_helpers)
#[must_use]
///
/// 篩型で絞らない: 番号はどの値でも (8・16・32 でなければ拒む)
#[flux_rs::spec(fn(i32) -> Option<Width>)]
pub const fn width_from(code: i32) -> Option<Width> {
    match code {
        8 => Some(Width::W8),
        16 => Some(Width::W16),
        32 => Some(Width::W32),
        _ => None,
    }
}

/// シフトの番号 (命令の中の 3 ビットの番号)。
///
/// # 契約
/// - 後: シフトの命令の中の 3 ビットの番号 (SAR は 7、6 は使わない) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Shift) -> i32{v: 0 <= v && v < 8})]
pub const fn shift_code(shift: Shift) -> i32 {
    match shift {
        Shift::Rol => 0,
        Shift::Ror => 1,
        Shift::Rcl => 2,
        Shift::Rcr => 3,
        Shift::Shl => 4,
        Shift::Shr => 5,
        Shift::Sar => 7,
    }
}

/// シフトの番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 7 でないか 6 なら `None`
/// - 後: 番号 `code` のシフト (shift_code の逆) @test(arith_matches_helpers)
#[must_use]
///
/// 篩型で絞らない: 番号はどの値でも (0 から 7 でないか 6 なら拒む)
#[flux_rs::spec(fn(i32) -> Option<Shift>)]
pub fn shift_from(code: i32) -> Option<Shift> {
    let bits = u8::try_from(code).ok().filter(|bits| *bits < 8 && *bits != 6)?;
    Some(Shift::from_bits(bits))
}

/// 条件の番号 (命令の中の 4 ビットの番号)。
///
/// # 契約
/// - 後: 条件の命令の中の 4 ビットの番号 @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Cond) -> i32{v: 0 <= v && v < 16})]
pub const fn cond_code(cond: Cond) -> i32 {
    match cond {
        Cond::O => 0,
        Cond::No => 1,
        Cond::B => 2,
        Cond::Ae => 3,
        Cond::E => 4,
        Cond::Ne => 5,
        Cond::Be => 6,
        Cond::A => 7,
        Cond::S => 8,
        Cond::Ns => 9,
        Cond::P => 10,
        Cond::Np => 11,
        Cond::L => 12,
        Cond::Ge => 13,
        Cond::Le => 14,
        Cond::G => 15,
    }
}

/// 条件の番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 15 でなければ `None`
/// - 後: 番号 `code` の条件 (cond_code の逆) @test(arith_matches_helpers)
#[must_use]
///
/// 篩型で絞らない: 番号はどの値でも (0 から 15 でなければ拒む)
#[flux_rs::spec(fn(i32) -> Option<Cond>)]
pub fn cond_from(code: i32) -> Option<Cond> {
    u8::try_from(code).ok().filter(|bits| *bits < 16).map(Cond::from_bits)
}

/// 掛け算・割り算の番号。
///
/// # 契約
/// - 後: 掛け算・割り算の番号 (MUL 0、IMUL 1、DIV 2、IDIV 3) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(MulDiv) -> i32{v: 0 <= v && v < 4})]
pub const fn muldiv_code(op: MulDiv) -> i32 {
    match op {
        MulDiv::Mul => 0,
        MulDiv::Imul => 1,
        MulDiv::Div => 2,
        MulDiv::Idiv => 3,
    }
}

/// 掛け算・割り算の番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 3 でなければ `None`
/// - 後: 番号 `code` の掛け算・割り算 (muldiv_code の逆) @test(arith_matches_helpers)
#[must_use]
///
/// 篩型で絞らない: 番号はどの値でも (0 から 3 でなければ拒む)
#[flux_rs::spec(fn(i32) -> Option<MulDiv>)]
pub const fn muldiv_from(code: i32) -> Option<MulDiv> {
    match code {
        0 => Some(MulDiv::Mul),
        1 => Some(MulDiv::Imul),
        2 => Some(MulDiv::Div),
        3 => Some(MulDiv::Idiv),
        _ => None,
    }
}

/// 割り算の結果の番号 (0 は成功)。
///
/// # 契約
/// - 後: 割り算の結果の番号 (成功 0、0 で割った 1、収まらない 2) @flux @test(arith_matches_helpers)
#[must_use]
#[flux_rs::spec(fn(Result<(), DivideError>) -> i32{v: 0 <= v && v < 3})]
pub const fn divide_code(result: Result<(), DivideError>) -> i32 {
    match result {
        Ok(()) => 0,
        Err(DivideError::ByZero) => 1,
        Err(DivideError::Overflow) => 2,
    }
}

/// 割り算の結果の番号から戻す。
///
/// # 契約
/// - 拒む: 0 から 2 でなければ `None`
/// - 後: 番号 `code` の割り算の結果 (divide_code の逆) @test(arith_matches_helpers)
#[must_use]
///
/// 篩型で絞らない: 番号はどの値でも (0 から 2 でなければ拒む)
#[flux_rs::spec(fn(i32) -> Option<Result<(), DivideError>>)]
pub const fn divide_from(code: i32) -> Option<Result<(), DivideError>> {
    match code {
        0 => Some(Ok(())),
        1 => Some(Err(DivideError::ByZero)),
        2 => Some(Err(DivideError::Overflow)),
        _ => None,
    }
}

/// 状態の記憶の整数の部分の初めの内容 (`cpu` と速い経路の番地 `bases` を書き、命令の数とトラップを 0 にする)。
///
/// # 契約
/// - 後: 状態の記憶の初めの内容: `cpu` のレジスタ・EIP・EFLAGS (遅延していない: LAZY_OP は 0)・FS と GS の基底と、速い経路の番地 `bases` を書き、命令の数とトラップは 0 @test(every_run_matches_the_reference_from_cold_to_optimized)
#[must_use]
///
/// 篩型で絞らない: 整数はどの値でも (状態の記憶へ写すだけ)
#[flux_rs::spec(fn(&sake_cpu::Cpu, Bases) -> [u8; _])]
pub fn encode(cpu: &sake_cpu::Cpu, bases: Bases) -> [u8; INTEGER_LEN] {
    let mut bytes = [0u8; INTEGER_LEN];
    let mut put = |offset: u32, value: u32| {
        let start = usize::try_from(offset).unwrap_or(usize::MAX);
        if let Some(target) = bytes.get_mut(start..start.saturating_add(4)) {
            target.copy_from_slice(&value.to_le_bytes());
        }
    };
    for (index, reg) in (0u32..).zip(sake_cpu::Reg::ALL) {
        put(REGS.saturating_add(index.saturating_mul(4)), cpu.reg(reg));
    }
    put(EIP, cpu.eip);
    put(FLAGS, cpu.flags.bits());
    put(LAZY_OP, 0);
    put(FS_BASE, cpu.fs_base);
    put(GS_BASE, cpu.gs_base);
    put(TLB_BASE, bases.tlb);
    put(REGION_BASE, bases.region);
    bytes
}

/// 状態の記憶の SIMD の部分 ([`MXCSR`] から終わりまで) の初めの内容。
///
/// # 契約
/// - 後: 初めに `cpu` の MXCSR、12 バイト後から XMM0 から XMM7 (リトルエンディアン) を書き、残りは 0 @test(xmm_crosses_the_state_only_when_simd_is_synced)
#[must_use]
///
/// 篩型で絞らない: 整数はどの値でも (状態の記憶へ写すだけ)
#[flux_rs::spec(fn(&sake_cpu::Cpu) -> [u8; _])]
pub fn encode_simd(cpu: &sake_cpu::Cpu) -> [u8; SIMD_LEN] {
    let mut bytes = [0u8; SIMD_LEN];
    if let Some(target) = bytes.get_mut(..4) {
        target.copy_from_slice(&cpu.sse.mxcsr().to_le_bytes());
    }
    if let Some(xmm) = bytes.get_mut(XMM_RANGE) {
        for (slot, value) in xmm.as_chunks_mut::<16>().0.iter_mut().zip(cpu.sse.xmm) {
            slot.copy_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// `bytes` の `at` からの 4 バイトの値 (リトルエンディアン)。
///
/// # 契約
/// - 拒む: `bytes` に収まらなければ `None`
/// - 後: `at` からの 4 バイトの値 @test(x87_state_round_trips_through_the_state_memory)
///
/// 篩型で絞らない: 位置はどの値でも (はみ出せば None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u32>)]
fn word_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at.checked_add(4)?)?.try_into().ok()?))
}

/// `bytes` の `at` からの 8 バイトの値 (リトルエンディアン)。
///
/// # 契約
/// - 拒む: `bytes` に収まらなければ `None`
/// - 後: `at` からの 8 バイトの値 @test(x87_state_round_trips_through_the_state_memory)
///
/// 篩型で絞らない: 位置はどの値でも (はみ出せば None)
#[flux_rs::spec(fn(&[u8], usize) -> Option<u64>)]
fn long_at(bytes: &[u8], at: usize) -> Option<u64> {
    Some(u64::from_le_bytes(bytes.get(at..at.checked_add(8)?)?.try_into().ok()?))
}

/// 状態の記憶の EFLAGS の欄 `flags` と遅延したフラグ (`op`・`a`・`b`) が表す EFLAGS。
///
/// # 契約
/// - 拒む: `op` が 0 でも演算の番号でもなければ `None`
/// - 後: `op` が 0 なら `flags`、でなければ LazyOp::from_code(op) の apply(a, b, flags) @test(lazy_flags_in_the_state_decode_to_the_reference_flags)
#[must_use]
///
/// 篩型で絞らない: フラグと引数はどの値でも (ビットの並びそのもの)
#[flux_rs::spec(fn(u32, u32, u32, u32) -> Option<u32>)]
pub fn flags(flags: u32, op: u32, a: u32, b: u32) -> Option<u32> {
    match op {
        0 => Some(flags),
        code => Some(sake_ssa::ir::LazyOp::from_code(code)?.apply(a, b, flags)),
    }
}

/// `run` が返った後の状態の記憶の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Returned {
    /// 実行した命令の数。
    pub steps: u64,
    /// そのうち、最適化の段のブロックが実行した命令の数。
    pub optimized_steps: u64,
    /// トラップの種類と値 (理由が [`Code::Trap`] のときだけ意味がある)。
    pub trap: (i32, i32),
    /// 最後に走ったブロックの先頭 ([`RUNNING`])。
    pub running: u32,
}

/// 状態の記憶から、レジスタ・EIP・フラグを `cpu` へ戻し、命令の数とトラップを返す。
///
/// # 契約
/// - 拒む: `bytes` が状態の記憶より短いか、二つの段の命令の数の和があふれるか、遅延したフラグの番号を知らなければ `None`
/// - 後: 状態の記憶のレジスタ・EIP・EFLAGS (遅延したフラグは作る) を `cpu` へ戻し、(命令の数 (二つの段の欄の和), 最適化の段の命令の数, トラップの種類と値, 最後に走ったブロックの先頭) を返す @test(every_run_matches_the_reference_from_cold_to_optimized)
/// - 変える: cpu
/// - 失敗: 変えうる cpu — 読めた語までのレジスタと EIP。INTEGER_LEN バイトの記憶なら失敗しない @test(every_run_matches_the_reference_from_cold_to_optimized)
///
/// 篩型で絞らない: 記憶はどの長さでも (短ければ拒む)
#[flux_rs::spec(fn(&[u8], &mut sake_cpu::Cpu) -> Option<Returned>)]
pub fn decode(bytes: &[u8], cpu: &mut sake_cpu::Cpu) -> Option<Returned> {
    let word = |offset: u32| word_at(bytes, usize::try_from(offset).ok()?);
    for (index, reg) in (0u32..).zip(sake_cpu::Reg::ALL) {
        cpu.set_reg(reg, word(REGS.saturating_add(index.saturating_mul(4)))?);
    }
    cpu.eip = word(EIP)?;
    cpu.flags = sake_cpu::Flags::from_bits(flags(word(FLAGS)?, word(LAZY_OP)?, word(LAZY_A)?, word(LAZY_B)?)?);
    let long = |offset: u32| long_at(bytes, usize::try_from(offset).ok()?);
    let (baseline_steps, optimized_steps) = (long(BASELINE_STEPS)?, long(OPTIMIZED_STEPS)?);
    let steps = baseline_steps.checked_add(optimized_steps)?;
    Some(Returned { steps, optimized_steps, trap: (word(TRAP_KIND)?.cast_signed(), word(TRAP_VALUE)?.cast_signed()), running: word(RUNNING)? })
}

/// 状態の記憶の SIMD の部分 ([`MXCSR`] から) の XMM を `cpu` へ戻す (MXCSR はブロックが変えないので戻さない)。
///
/// # 契約
/// - 拒む: `bytes` が SIMD_LEN バイトより短ければ `None` (`cpu` は変えない)
/// - 後: 12 バイト後からの XMM0 から XMM7 を `cpu` へ戻す @test(xmm_crosses_the_state_only_when_simd_is_synced)
/// - 変える: cpu
///
/// 篩型で絞らない: 記憶はどの長さでも (短ければ拒む)
#[flux_rs::spec(fn(&[u8], &mut sake_cpu::Cpu) -> Option<()>)]
pub fn decode_simd(bytes: &[u8], cpu: &mut sake_cpu::Cpu) -> Option<()> {
    let xmm = bytes.get(XMM_RANGE)?;
    for (slot, value) in xmm.as_chunks::<16>().0.iter().zip(cpu.sse.xmm.iter_mut()) {
        *value = u128::from_le_bytes(*slot);
    }
    Some(())
}
