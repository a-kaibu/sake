//! 生成したコードが取り込むホストの関数。

use sake_num::{Absent, Clamped, OrAbsent as _};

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
