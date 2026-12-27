//! 演算の意味: 値とフラグだけで決まる純粋な関数。
//!
//! 参照実行器はここを呼び、コンパイラは同じ定義から出発する。メモリ・レジスタ・fault は
//! 扱わない。未定義のフラグは [`Update::undefined`] に載せ、実機との比較ではそこを除く。

use sake_isa::Operands;
use crate::state::{Flags, Masked, Width};

mod bcd;

pub use self::bcd::{Bcd, bcd};

mod shifts;
pub use self::shifts::{Shift, Turns, Filler, shift, double_shift};
mod muldiv;
pub use self::muldiv::{Pair, mul, imul, DivideError, div, idiv, imul_truncating};
mod cond;
pub use self::cond::{Cond};

/// 演算によるフラグの変更。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
///
/// 値と未定義のビットは、作るときに必ず `mask` の中へ切り詰める (フィールドは非公開)。
pub struct Update {
    mask: u32,
    value: u32,
    undefined: u32,
}

impl Update {
    /// 何も変えない。
    pub const NONE: Update = Update::new(Masked { mask: 0, value: 0 }, 0);

    /// `mask` のビットを `value` へ書き換え、そのうち `undefined` を未定義とする変更。
    /// `mask` の外の `value`・`undefined` のビットは捨てる。
    ///
    /// # 契約
    /// - 後: `mask` のビットを書き換え、値と未定義のビットを `mask` の中へ切り詰めた変更 @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn new(Masked { mask, value }: Masked<u32>, undefined: u32) -> Update {
        Update { mask, value: value & mask, undefined: undefined & mask }
    }

    /// 書き換えるビット。
    ///
    /// # 契約
    /// - 後: 書き換えるビット @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn mask(self) -> u32 {
        self.mask
    }

    /// 書き換える値 (`mask` の外は常に 0)。
    ///
    /// # 契約
    /// - 後: 書き換える値 (`mask` の外は 0) @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn value(self) -> u32 {
        self.value
    }

    /// `mask` のうち、命令の仕様が値を定めていないビット。
    ///
    /// # 契約
    /// - 後: `mask` のうち命令の仕様が値を定めていないビット @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn undefined(self) -> u32 {
        self.undefined
    }

    /// 書き換えるビットを `mask` に狭めたもの。
    ///
    /// # 契約
    /// - 後: 書き換えるビットを `mask` との共通部分に狭め、値と未定義のビットもそこへ切り詰めた変更 @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn within(self, mask: u32) -> Update {
        Update::new(Masked { mask: self.mask & mask, value: self.value }, self.undefined)
    }

    /// `flags` に適用した結果。
    ///
    /// # 契約
    /// - 後: `flags` の `mask` のビットを値で置き換え、他は同じフラグ @test(an_update_keeps_its_bits_inside_the_mask)
    #[must_use]
    pub const fn apply(self, flags: Flags) -> Flags {
        flags.with(Masked { mask: self.mask, value: self.value })
    }
}

/// 0 か `bit`。
#[flux_rs::spec(fn(condition: bool, bit: u32) -> u32[if condition { bit } else { 0 }])]
const fn when(condition: bool, bit: u32) -> u32 {
    if condition { bit } else { 0 }
}

/// 結果から決まる符号・ゼロ・パリティ。
const fn szp(width: Width, result: u32) -> u32 {
    let result = result & width.mask();
    when(result & width.sign() != 0, Flags::SF)
        | when(result == 0, Flags::ZF)
        | when((result & 0xFF).count_ones() & 1 == 0, Flags::PF)
}

/// 64 ビットの下位 32 ビット。
///
/// # 契約
/// - 後: `value` の下位 32 ビット @test(the_reference_interpreter_matches_the_real_cpu) @test(mmx_instructions_match_the_cpu)
#[must_use]
pub const fn low32(value: u64) -> u32 {
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// 32 ビットを 0 拡張する (`u64::from` は const fn で使えない)。
const fn wide(value: u32) -> u64 {
    let bytes = value.to_le_bytes();
    u64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], 0, 0, 0, 0])
}

/// 幅 `width` の符号つき整数として 64 ビットへ広げる。
const fn signed(width: Width, value: u32) -> i64 {
    let bytes = width.sign_extend(value).to_le_bytes();
    let fill = if bytes[3] & 0x80 == 0 { 0 } else { 0xFF };
    i64::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3], fill, fill, fill, fill])
}

/// 64 ビットの符号つき整数の下位 32 ビット。
const fn low32_signed(value: i64) -> u32 {
    let bytes = value.to_le_bytes();
    u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]])
}

/// `a + b + carry`。
///
/// # 契約
/// - 後: 幅 `width` の `a + b + carry` (切り詰めた値) と、6 つの状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(add_and_sub_stay_in_width)
#[must_use]
pub const fn add(width: Width, Operands { a, b }: Operands<u32>, carry: bool) -> (u32, Update) {
    let (a, b) = (a & width.mask(), b & width.mask());
    let sum = wide(a).wrapping_add(wide(b)).wrapping_add(if carry { 1 } else { 0 });
    let result = low32(sum) & width.mask();
    let value = szp(width, result)
        | when(sum >> width.bits() != 0, Flags::CF)
        | when((a ^ b ^ result) & 0x10 != 0, Flags::AF)
        | when((a ^ result) & (b ^ result) & width.sign() != 0, Flags::OF);
    (result, Update::new(Masked { mask: Flags::STATUS, value }, 0))
}

/// `a - b - borrow`。
///
/// # 契約
/// - 後: 幅 `width` の `a - b - borrow` (切り詰めた値) と、6 つの状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(add_and_sub_stay_in_width)
#[must_use]
pub const fn sub(width: Width, Operands { a, b }: Operands<u32>, borrow: bool) -> (u32, Update) {
    let (a, b) = (a & width.mask(), b & width.mask());
    let taken = wide(b).wrapping_add(if borrow { 1 } else { 0 });
    let result = low32(wide(a).wrapping_sub(taken)) & width.mask();
    let value = szp(width, result)
        | when(wide(a) < taken, Flags::CF)
        | when((a ^ b ^ result) & 0x10 != 0, Flags::AF)
        | when((a ^ b) & (a ^ result) & width.sign() != 0, Flags::OF);
    (result, Update::new(Masked { mask: Flags::STATUS, value }, 0))
}

/// ビットごとの演算 (AND・OR・XOR・TEST) の結果に対するフラグ。
///
/// # 契約
/// - 後: 幅 `width` に切り詰めた `result` と、CF・OF を 0、SF・ZF・PF を結果から決め、AF を未定義とする変更 @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
pub const fn logic(width: Width, result: u32) -> (u32, Update) {
    let result = result & width.mask();
    (result, Update::new(Masked { mask: Flags::STATUS, value: szp(width, result) }, Flags::AF))
}

/// `a + 1`。キャリーは変えない。
///
/// # 契約
/// - 後: 幅 `width` の `a + 1` と、CF を除く状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(unary_operations_stay_in_width)
#[must_use]
pub const fn inc(width: Width, a: u32) -> (u32, Update) {
    let (result, update) = add(width, Operands { a, b: 1 }, false);
    (result, update.within(!Flags::CF))
}

/// `a - 1`。キャリーは変えない。
///
/// # 契約
/// - 後: 幅 `width` の `a - 1` と、CF を除く状態フラグの変更 @test(the_reference_interpreter_matches_the_real_cpu) @kani(unary_operations_stay_in_width)
#[must_use]
pub const fn dec(width: Width, a: u32) -> (u32, Update) {
    let (result, update) = sub(width, Operands { a, b: 1 }, false);
    (result, update.within(!Flags::CF))
}

/// `0 - a`。
///
/// # 契約
/// - 後: 幅 `width` の `0 - a` と、状態フラグの変更 (CF は `a` が 0 でないとき) @test(the_reference_interpreter_matches_the_real_cpu) @kani(unary_operations_stay_in_width)
#[must_use]
pub const fn neg(width: Width, a: u32) -> (u32, Update) {
    sub(width, Operands { a: 0, b: a }, false)
}

/// 最も下の 1 のビットの位置。`a` が 0 なら `None` (ZF が立ち、宛先は変わらない)。
///
/// # 契約
/// - 後: `a` が 0 なら `None` と ZF を立てる変更、でなければ最も下 (`reverse` なら最も上) の 1 のビットの位置と ZF を落とす変更 (他の状態フラグは未定義) @test(the_reference_interpreter_matches_the_real_cpu) @kani(bit_scan_finds_a_set_bit)
#[must_use]
pub const fn bit_scan(reverse: bool, width: Width, a: u32) -> (Option<u32>, Update) {
    let a = a & width.mask();
    let found = if a == 0 {
        None
    } else if reverse {
        a.checked_ilog2()
    } else {
        Some(a.trailing_zeros())
    };
    let update =
        Update::new(Masked { mask: Flags::STATUS, value: when(a == 0, Flags::ZF) }, Flags::STATUS & !Flags::ZF);
    (found, update)
}

/// ビット検査 (BT 系) のフラグ: キャリーに選んだビットが入る。
///
/// # 契約
/// - 後: CF に `bit` を入れ、ZF は変えず、OF・SF・AF・PF を未定義とする変更 @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
pub const fn bit_test(bit: bool) -> Update {
    Update::new(Masked { mask: Flags::STATUS & !Flags::ZF, value: when(bit, Flags::CF) }, Flags::OF | Flags::SF | Flags::AF | Flags::PF)
}
