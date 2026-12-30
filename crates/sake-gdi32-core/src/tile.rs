//! ビットマップの模様のブラシの計算: 原点から並べた模様の中の位置と、模様の行の読み方。ゲストの DIB の見出しの色の数もここで決める。
//!
//! 模様を作るのと塗るのは `sake-gdi32` の `tile` と `draw`。

use sake_num::{Absent, OrAbsent as _, host_len};

use crate::surface::Depth;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 色の表の一つ (RGBQUAD) のバイト数。
const QUAD_LEN: u32 = 4;

/// 詰めた DIB の色の表の数。見出しの biClrUsed が `used` で、0 はビット数の全て。色の表の無い形式は 0。
///
/// # 契約
/// - 拒む: 色の表のある形式で `used` が 2^ビット数を超えれば `None` @test(the_table_holds_at_most_every_index)
/// - 後: 色の表の数 @test(the_table_holds_at_most_every_index)
#[must_use]
pub const fn color_entries(depth: Depth, used: u32) -> Option<u32> {
    let full = match depth {
        Depth::Indexed1 => 2,
        Depth::Indexed4 => 16,
        Depth::Indexed8 => 256,
        Depth::Rgb555 | Depth::Rgb565 | Depth::Rgb24 | Depth::Rgb32 => return Some(0),
    };
    if used > full {
        None
    } else if used == 0 {
        Some(full)
    } else {
        Some(used)
    }
}

/// 詰めた DIB の色表の番地と色の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    /// 色表の番地。
    pub at: u32,
    /// 色の数。
    pub count: u32,
}

/// 色表の直後の番地 (画素の始まり)。
///
/// # 契約
/// - 拒む: 番地が溢れれば `None` @test(the_pixels_follow_the_table)
#[must_use]
pub const fn after_table(Table { at, count }: Table) -> Option<u32> {
    at.checked_add(table_len(count))
}

/// `entries` 個の色の表のバイト数。32 ビットに入らなければ `u32::MAX`。
///
/// # 契約
/// - 後: 一つ 4 バイトの合計 @test(the_table_is_four_bytes_an_entry)
#[must_use]
pub const fn table_len(entries: u32) -> u32 {
    entries.saturating_mul(QUAD_LEN)
}

/// 模様を並べる軸一つ: 装置の座標の原点 `origin` から `size` ごと。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Axis {
    /// ブラシの原点。
    pub origin: i32,
    /// 模様の大きさ。
    pub size: u32,
}

/// 模様の一画素のバイト数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step(pub u32);

/// 模様の行一つの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 画素の数。
    pub size: u32,
    /// 一画素のバイト数。
    pub step: Step,
}

/// 装置の座標 `at` の、原点 `origin` から大きさ `size` で並べた模様の中の位置。
///
/// # 契約
/// - 前: `axis.size` は 0 でない
/// - 後: 原点からの差を大きさで割った、0 以上で大きさより小さい余り (大きさが 0 なら 0) @kani(gdi_tile_wrap) @test(sake::guests bmpmake::the_default_host_matches_windows)
#[must_use]
pub fn wrap(at: u32, axis: Axis) -> u32 {
    let Axis { origin, size } = axis;
    let inside = i64::from(at).saturating_sub(i64::from(origin)).checked_rem_euclid(i64::from(size)).absent(Absent::DividedByZero, 0);
    let [a, b, c, d, ..] = inside.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 模様の行の読み方。どちらになるかは模様と転送先の混ぜ方で決まる (guest/patshape.golden の operations と figures)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reading {
    /// 模様の値を写す・反転して写す・転送先と XOR する。幅 4 以上の模様は、原点からの差のとおりの画素から始まる。
    Plain,
    /// 他の混ぜ方。どの幅の模様も [`Reading::Plain`] の幅 3 以下と同じ。
    Mixed,
}

/// `Reading::Plain` で、原点からの差を符号なしで読む模様の幅の最大。
const NARROW: u32 = 3;

impl Reading {
    /// 三項の ROP の番号 `code` の読み方。
    ///
    /// # 契約
    /// - 後: 模様だけを写す 0xF0、反転して写す 0x0F、転送先と XOR する 0x5A だけが `Plain` @test(sake::guests patmix::the_default_host_matches_windows) @test(sake::guests patshape::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_rop3(code: u8) -> Reading {
        match code {
            0xF0 | 0x0F | 0x5A => Reading::Plain,
            _ => Reading::Mixed,
        }
    }

    /// ROP2 の形 `mode` の読み方。
    ///
    /// # 契約
    /// - 後: R2_COPYPEN・R2_NOTCOPYPEN・R2_XORPEN だけが `Plain` @kani(gdi_tile_readings) @test(sake::guests patshape::the_default_host_matches_windows)
    #[must_use]
    pub const fn of_rop2(mode: u32) -> Reading {
        match mode {
            4 | 7 | 13 => Reading::Plain,
            _ => Reading::Mixed,
        }
    }
}

/// 装置の座標 `left` から塗り始める行が最初に読む、幅 `size` の模様の行の中のバイトの位置 (`step` は一画素のバイト数)。
///
/// 原点より左から始まる行は、幅 3 以下の模様か [`Reading::Mixed`] なら、負の差のバイト数を符号なしの 32 ビットと読んだ余りから始まる。
/// 24 ビットの面では画素の境に揃わず、色のバイトがずれる (guest/patphase.golden)。
///
/// # 契約
/// - 前: `size` は 0 でなく、`size * step` は 2^32 より小さい
/// - 後: 模様の行のバイト数より小さい位置。原点か右から始まる行では、どちらの読み方も原点からの差のとおりの画素の先頭 @kani(gdi_tile_lead) @test(sake::guests patphase::the_default_host_matches_windows) @test(sake::guests patmix::the_default_host_matches_windows)
#[must_use]
pub fn lead(left: u32, axis: Axis, step: Step, reading: Reading) -> u32 {
    let (Axis { origin, size }, Step(step)) = (axis, step);
    if reading == Reading::Plain && size > NARROW {
        return wrap(left, axis).wrapping_mul(step);
    }
    let bytes = left.wrapping_sub(origin.cast_unsigned()).wrapping_mul(step);
    bytes.checked_rem(size.wrapping_mul(step)).absent(Absent::DividedByZero, 0)
}

/// 幅 `size` の模様の行 `row` の、バイトの位置 `at` (行のバイト数で折り返す) から始まる画素の値。
///
/// # 契約
/// - 前: `step` は 1 から 4 で、`row` は一画素に一つの生の値を `size` 個以上持つ
/// - 後: 画素の境なら生の値そのまま。境でなければ (24 ビットの面だけ) 隣り合う二つの値のバイトを続けて読んだ値 @kani(gdi_tile_pixel) @test(sake::guests patphase::the_default_host_matches_windows)
#[must_use]
pub fn pixel(row: &[u32], at: u32, run: Run) -> u32 {
    let Run { size, step: Step(step) } = run;
    let whole = size.wrapping_mul(step);
    let at = at.checked_rem(whole).absent(Absent::DividedByZero, 0);
    let (index, inside) = (at.checked_div(step).absent(Absent::DividedByZero, 0), at.checked_rem(step).absent(Absent::DividedByZero, 0));
    let first = row.get(host_len(index)).copied().absent(Absent::PastEnd, 0);
    if inside == 0 {
        return first;
    }
    let next = if index.wrapping_add(1) < size { index.wrapping_add(1) } else { 0 };
    let second = row.get(host_len(next)).copied().absent(Absent::PastEnd, 0);
    let shift = inside.wrapping_mul(8);
    let keep = step.wrapping_mul(8).wrapping_sub(shift);
    let mask = u32::MAX.wrapping_shr(32u32.wrapping_sub(step.wrapping_mul(8)));
    (first.wrapping_shr(shift) | second.wrapping_shl(keep)) & mask
}
