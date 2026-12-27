//! 乗算と除算。

use sake_isa::Operands;
use crate::state::{Flags, Masked, Width};
use super::{Update, low32, low32_signed, signed, when, wide};

/// 掛け算・割り算の前と後の、累算器の二つの半分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// 下位 (AL・AX・EAX)。8 ビットの掛け算では AX 全体の下位 8 ビット。
    pub low: u32,
    /// 上位 (AH・DX・EDX)。
    pub high: u32,
}

/// 掛け算で未定義になるフラグ。
pub(super) const MUL_UNDEFINED: u32 = Flags::SF | Flags::ZF | Flags::AF | Flags::PF;

/// 符号なしの掛け算 `a * b`。結果は幅の 2 倍。
///
/// # 契約
/// - 後: 幅 `width` の符号なしの積の下位と上位、上位が 0 でなければ CF・OF を立てる変更 (SF・ZF・AF・PF は未定義) @test(the_reference_interpreter_matches_the_real_cpu) @kani(multiplications_never_panic_and_stay_in_width)
#[must_use]
pub const fn mul(width: Width, Operands { a, b }: Operands<u32>) -> (Pair, Update) {
    let product = wide(a & width.mask()).wrapping_mul(wide(b & width.mask()));
    let pair = Pair { low: low32(product) & width.mask(), high: low32(product >> width.bits()) & width.mask() };
    let value = when(pair.high != 0, Flags::CF | Flags::OF);
    (pair, Update::new(Masked { mask: Flags::STATUS, value }, MUL_UNDEFINED))
}

/// 符号つきの掛け算 `a * b`。結果は幅の 2 倍。
///
/// # 契約
/// - 後: 幅 `width` の符号つきの積の下位と上位、積が下位に収まらなければ CF・OF を立てる変更 (SF・ZF・AF・PF は未定義) @test(the_reference_interpreter_matches_the_real_cpu) @kani(multiplications_never_panic_and_stay_in_width)
#[must_use]
pub const fn imul(width: Width, Operands { a, b }: Operands<u32>) -> (Pair, Update) {
    let product = signed(width, a).wrapping_mul(signed(width, b));
    let low = low32_signed(product) & width.mask();
    let high = low32_signed(product >> width.bits()) & width.mask();
    let value = when(signed(width, low) != product, Flags::CF | Flags::OF);
    (Pair { low, high }, Update::new(Masked { mask: Flags::STATUS, value }, MUL_UNDEFINED))
}

/// 割り算の失敗。CPU はどちらも同じ例外 (#DE) にするが、OS は区別して報告する。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DivideError {
    /// 0 で割った。
    ByZero,
    /// 商が幅に収まらない。
    Overflow,
}

/// 符号なしの割り算。`high:low` を `divisor` で割り、商を `low`、余りを `high` に返す。
///
/// # 契約
/// - 拒む: 除数が 0 なら `ByZero`、商が幅に収まらなければ `Overflow`
/// - 後: `high:low` を `divisor` で割った商 (下位) と余り (上位)、状態フラグは全て未定義 @test(the_reference_interpreter_matches_the_real_cpu) @test(unsigned_division_is_exact_in_16_bits) @test(unsigned_division_is_exact_in_32_bits) @kani(unsigned_division_is_exact_in_8_bits)
pub const fn div(width: Width, Pair { low, high }: Pair, divisor: u32) -> Result<(Pair, Update), DivideError> {
    let divisor = wide(divisor & width.mask());
    if divisor == 0 {
        return Err(DivideError::ByZero);
    }
    let dividend = (wide(high & width.mask()) << width.bits()) | wide(low & width.mask());
    let quotient = dividend / divisor;
    if quotient > wide(width.mask()) {
        return Err(DivideError::Overflow);
    }
    let pair = Pair { low: low32(quotient), high: low32(dividend % divisor) };
    Ok((pair, Update::new(Masked { mask: Flags::STATUS, value: 0 }, Flags::STATUS)))
}

/// 符号つきの割り算。商は 0 の方向へ丸め、余りは被除数と同じ符号になる。
///
/// # 契約
/// - 拒む: 除数が 0 なら `ByZero`、商が幅に収まらなければ `Overflow`
/// - 後: 符号つきの `high:low` を `divisor` で割った、0 の方向へ丸めた商 (下位) と被除数と同じ符号の余り (上位)、状態フラグは全て未定義 @test(the_reference_interpreter_matches_the_real_cpu) @kani(signed_division_never_panics)
pub const fn idiv(width: Width, Pair { low, high }: Pair, divisor: u32) -> Result<(Pair, Update), DivideError> {
    let divisor = signed(width, divisor);
    if divisor == 0 {
        return Err(DivideError::ByZero);
    }
    let joined = (wide(high & width.mask()) << width.bits()) | wide(low & width.mask());
    // 被除数は幅の 2 倍の符号つき整数。幅が 32 なら 64 ビットそのもの、それ以外は符号を広げる。
    let dividend = match width {
        Width::W8 => signed(Width::W16, low32(joined)),
        Width::W16 => signed(Width::W32, low32(joined)),
        Width::W32 => i64::from_le_bytes(joined.to_le_bytes()),
    };
    // i64::MIN / -1 だけは 64 ビットでも表せない。商が幅に収まらない場合の一つである。
    let Some(quotient) = dividend.checked_div(divisor) else { return Err(DivideError::Overflow) };
    let Some(remainder) = dividend.checked_rem(divisor) else { return Err(DivideError::Overflow) };
    if signed(width, low32_signed(quotient)) != quotient {
        return Err(DivideError::Overflow);
    }
    let pair = Pair { low: low32_signed(quotient) & width.mask(), high: low32_signed(remainder) & width.mask() };
    Ok((pair, Update::new(Masked { mask: Flags::STATUS, value: 0 }, Flags::STATUS)))
}

/// 切り詰める符号つきの掛け算 (オペランドが 2 つ・3 つの IMUL)。
///
/// # 契約
/// - 後: 幅 `width` の符号つきの積の下位と、`imul` と同じフラグの変更 @test(the_reference_interpreter_matches_the_real_cpu)
#[must_use]
pub const fn imul_truncating(width: Width, Operands { a, b }: Operands<u32>) -> (u32, Update) {
    let (pair, update) = imul(width, Operands { a, b });
    (pair.low, update)
}
