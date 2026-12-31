//! DirectDraw の色表: 作るときの旗の受け付け、項目の範囲と大きさ、書き換えられる項目。

pub mod calls;
pub mod dc;
pub mod effects;
#[cfg(test)]
mod tests;

/// DDPCAPS_4BIT。
pub const FOUR_BIT: u32 = 0x1;
/// DDPCAPS_8BITENTRIES。
pub const INDEX_ENTRIES: u32 = 0x2;
/// DDPCAPS_8BIT。
pub const EIGHT_BIT: u32 = 0x4;
/// DDPCAPS_INITIALIZE。
pub const INITIALIZE: u32 = 0x8;
/// DDPCAPS_PRIMARYSURFACE。
pub const PRIMARY: u32 = 0x10;
/// DDPCAPS_ALLOW256。
pub const ALLOW256: u32 = 0x40;
/// DDPCAPS_1BIT。
pub const ONE_BIT: u32 = 0x100;
/// DDPCAPS_2BIT。
pub const TWO_BIT: u32 = 0x200;
/// DDPCAPS_ALPHA。
pub const ALPHA: u32 = 0x400;

/// 色数を決める旗。
const DEPTHS: u32 = ONE_BIT | TWO_BIT | FOUR_BIT | EIGHT_BIT;
/// 受け付ける旗の全て。
const KNOWN: u32 = DEPTHS | INDEX_ENTRIES | INITIALIZE | PRIMARY | ALLOW256 | ALPHA;

/// 作れる色表。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Made {
    /// GetCaps が返す旗。
    pub caps: u32,
    /// 項目の数。
    pub colors: u32,
    /// 項目が 1 バイトの番号か。
    pub indexed: bool,
}

/// 旗 `flags` で作る色表。
///
/// 実機 (ddpal.golden): 深さは 1 つだけ要る。PRIMARY は常に、ALLOW256 は 8 ビット以外で、8BITENTRIES は 8 ビットで
/// DDERR_INVALIDPARAMS。知らない旗も同じ (ddver.golden)。GetCaps は INITIALIZE と ALPHA を落とす。
///
/// # 契約
/// - 拒む: 上の組に当たるなら `None` @kani(ddraw_palettes_take_one_depth)
/// - 後: 旗は INITIALIZE と ALPHA を落としたもの、数は深さの色数 @kani(ddraw_palettes_take_one_depth)
#[must_use]
pub const fn made(flags: u32) -> Option<Made> {
    if flags & !KNOWN != 0
        || (flags & DEPTHS).count_ones() != 1
        || flags & PRIMARY != 0
        || (flags & ALLOW256 != 0 && flags & EIGHT_BIT == 0)
        || (flags & INDEX_ENTRIES != 0 && flags & EIGHT_BIT != 0)
    {
        return None;
    }
    Some(Made { caps: flags & !(INITIALIZE | ALPHA), colors: colors(flags), indexed: flags & INDEX_ENTRIES != 0 })
}

/// 深さの旗に応じた色数。
///
/// # 契約
/// - 後: 1 ビットは 2、2 ビットは 4、4 ビットは 16、他は 256 @kani(ddraw_palettes_take_one_depth)
#[must_use]
pub const fn colors(caps: u32) -> u32 {
    if caps & ONE_BIT != 0 { 2 } else if caps & TWO_BIT != 0 { 4 } else if caps & FOUR_BIT != 0 { 16 } else { 256 }
}

/// 色表の項目の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry(pub u32);

/// 色表の項目の並び: `first` から `count` 個。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    /// 最初の番号。
    pub first: u32,
    /// 個数。
    pub count: u32,
}

/// SetEntries が項目 `index` を書き換えるか。
///
/// # 契約
/// - 前: `caps` は作った色表の DDPCAPS_*
/// - 後: 8 ビットで ALLOW256 の無い色表の最初と最後の項目 (黒と白) だけ偽 @kani(ddraw_palette_keeps_black_and_white)
#[must_use]
pub const fn writes(caps: u32, index: Entry) -> bool {
    caps & (ALLOW256 | EIGHT_BIT) != EIGHT_BIT || (index.0 != 0 && index.0 != 255)
}

/// 色数 `colors` の色表の、`run` の項目の範囲。
///
/// # 契約
/// - 拒む: 空か、色数を超える範囲なら `None` @kani(ddraw_palette_spans_stay_inside)
/// - 後: 色数に収まる `count` 個の範囲 @kani(ddraw_palette_spans_stay_inside)
#[must_use]
pub fn span(colors: u32, run: Run) -> Option<core::ops::Range<u32>> {
    let Run { first, count } = run;
    let end = first.checked_add(count)?;
    (first < end && end <= colors).then_some(first..end)
}

/// 呼び出し側の表の `count` 項目のバイト数。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None` @test(palette::tests::a_table_is_four_bytes_a_color)
/// - 後: 番号の表は 1 項目 1 バイト、色の表は PALETTEENTRY の 4 バイト @test(palette::tests::a_table_is_four_bytes_a_color)
#[must_use]
pub const fn table_bytes(made: Made, count: u32) -> Option<u32> {
    if made.indexed { Some(count) } else { count.checked_mul(4) }
}

/// 黒と白に固定される色表なら、最初を黒、最後を白にする (フラグのバイトは残す)。
///
/// # 契約
/// - 後: [`writes`] が偽の項目だけが黒か白になる @test(palette::tests::reserved_ends_become_black_and_white)
pub const fn reserve_ends(caps: u32, table: &mut [[u8; 4]]) {
    if writes(caps, Entry(0)) {
        return;
    }
    if let Some(first) = table.first_mut() {
        let [.., flags] = *first;
        *first = [0, 0, 0, flags];
    }
    if let Some(last) = table.last_mut() {
        let [.., flags] = *last;
        *last = [0xFF, 0xFF, 0xFF, flags];
    }
}

/// 明るさを変えない表の `at` 番目のバイト。
///
/// # 契約
/// - 後: 三つの色のどれも、番号 `n` の語が `n * 0x101` になるバイト (上と下のバイトが `n`) @kani(ddraw_identity_ramp)
#[must_use]
pub const fn identity_level(at: u32) -> u8 {
    let [level, ..] = (at >> 1).to_le_bytes();
    level
}
