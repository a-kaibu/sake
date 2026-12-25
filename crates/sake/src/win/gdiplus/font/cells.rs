//! 書体の寸法 (`GpFontFamily` の em・上・下・行) を、書体の表の値から決める規則と、フォントの行の高さ。

#[cfg(kani)]
mod proofs;

use crate::win::real::Real;

/// 書体の表の、寸法を決める値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Measured {
    /// head の unitsPerEm。
    pub(super) em: u16,
    /// OS/2 の fsSelection。
    pub(super) selection: u16,
    /// OS/2 の usWinAscent。
    pub(super) win_ascent: u16,
    /// OS/2 の usWinDescent。
    pub(super) win_descent: u16,
    /// OS/2 の sTypoAscender・sTypoDescender・sTypoLineGap。
    pub(super) typo: [i16; 3],
    /// hhea の ascender・descender・lineGap。
    pub(super) mac: [i16; 3],
}

/// 書体の寸法 (em の単位)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::gdiplus) struct Cells {
    /// em。0 でない。
    pub(in crate::win::gdiplus) em: u16,
    /// 上の高さ。
    pub(in crate::win::gdiplus) ascent: u16,
    /// 下の深さ。
    pub(in crate::win::gdiplus) descent: u16,
    /// 行の高さ。
    pub(in crate::win::gdiplus) line: u16,
}

/// fsSelection の USE_TYPO_METRICS。
const USE_TYPO: u16 = 0x80;
/// 上と下の和に足す行の間の最大。
const MOST_GAP: i32 = 0x7fff;

/// 下の 16 ビット。
///
/// # 契約
/// - 後: `value` を 65536 で割った余り @kani(gdiplus_font_cells)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn(i32) -> u16)]
const fn low(value: i32) -> u16 {
    let [first, second, _, _] = value.to_le_bytes();
    u16::from_le_bytes([first, second])
}

/// 三つの数の和。
///
/// # 契約
/// - 後: 16 ビットの数の和なので、32 ビットに必ず収まる @kani(gdiplus_font_cells)
///
/// 篩型で絞らない: 数はどの値でも
#[flux_rs::spec(fn(i32, i32, i32) -> i32)]
const fn sum(one: i32, other: i32, last: i32) -> i32 {
    one.wrapping_add(other).wrapping_add(last)
}

impl Cells {
    /// 表の値 `measured` の書体の寸法。
    ///
    /// # 契約
    /// - 拒む: em が 0 なら `None` (Windows は書体を加えない)
    /// - 後: USE_TYPO_METRICS があれば typo の値の正の部分と、その和に lineGap を足した行。無ければ usWinAscent と usWinDescent の大きさ (どちらも 0 なら hhea の値) と、
    ///   hhea の行がそれより高ければ 32767 まで広げた行。どれも 65536 で割った余り @test(sake::guests gdipfam::the_default_host_matches_windows) @kani(gdiplus_font_cells)
    ///
    /// 篩型で絞らない: 書体の値はどの値でも
    #[flux_rs::spec(fn(Measured) -> Option<Cells>)]
    pub(super) fn of(measured: Measured) -> Option<Cells> {
        let Measured { em, selection, win_ascent, win_descent, typo: [typo_ascent, typo_descent, typo_gap], mac: [mac_ascent, mac_descent, mac_gap] } = measured;
        if em == 0 {
            return None;
        }
        if selection & USE_TYPO != 0 {
            let ascent = i32::from(typo_ascent).max(0);
            let descent = i32::from(typo_descent).wrapping_neg().max(0);
            return Some(Cells { em, ascent: low(ascent), descent: low(descent), line: low(sum(ascent, descent, i32::from(typo_gap))) });
        }
        // hhea の ascender は、符号の無い数として読む。
        let mac = (mac_ascent.cast_unsigned(), mac_descent.unsigned_abs());
        let win = (win_ascent, win_descent.cast_signed().unsigned_abs());
        let (ascent, descent) = if win == (0, 0) { mac } else { win };
        let (above, below) = (i32::from(ascent), i32::from(descent));
        let used = above.wrapping_add(below);
        let spare = sum(i32::from(mac.0), i32::from(mac.1), i32::from(mac_gap)).wrapping_sub(used);
        Some(Cells { em, ascent, descent, line: low(used.wrapping_add(spare.clamp(0, MOST_GAP))) })
    }

    /// em の大きさが `size` の行の高さ。
    ///
    /// # 契約
    /// - 後: `size` に行の高さを掛けてから em で割った数 @test(sake::guests gdipfont::the_default_host_matches_windows)
    pub(super) fn height(self, size: Real) -> Real {
        size * Real::from_int(i32::from(self.line)) / Real::from_int(i32::from(self.em))
    }
}
