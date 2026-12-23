//! 表示装置が転送でする、画素の形式の変換とキーの照らし方。どちらも画素一つの値だけの規則で、面もメモリも知らない。

use super::plane::Format;

/// 画素の値の中の、一つの色の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Channel {
    /// ビットの数。色が無ければ 0。
    bits: u32,
    /// 一番下のビットの位置。
    shift: u32,
}

/// 赤・緑・青・α の場所。色表の番号は、灰色の明るさとして三つの色を兼ねる (実機: 表示装置は、付けた色表を読まない — guest/ddcross.golden)。
///
/// # 契約
/// - 拒む: 表示装置が変換しない形式は `None`
/// - 後: 色ごとの場所。色どうしは、8 ビットの番号のほかは重ならない @kani(ddraw_tints_keep_each_channel)
///
/// 篩型で絞らない: 列挙子を見るだけ
#[flux_rs::spec(fn(Format) -> Option<[Channel; 4]>)]
const fn channels(format: Format) -> Option<[Channel; 4]> {
    let [red, green, blue, alpha] = match format {
        Format::Rgb32 => [(8, 16), (8, 8), (8, 0), (0, 0)],
        Format::Argb32 => [(8, 16), (8, 8), (8, 0), (8, 24)],
        Format::Rgb555 => [(5, 10), (5, 5), (5, 0), (0, 0)],
        Format::Argb1555 => [(5, 10), (5, 5), (5, 0), (1, 15)],
        Format::Rgb565 => [(5, 11), (6, 5), (5, 0), (0, 0)],
        Format::Argb4444 => [(4, 8), (4, 4), (4, 0), (4, 12)],
        Format::Indexed8 => [(8, 0), (8, 0), (8, 0), (0, 0)],
        Format::Rgb24 | Format::Raw(_) => return None,
    };
    Some([at(red), at(green), at(blue), at(alpha)])
}

/// 色の場所。
///
/// # 契約
/// - 後: 渡したビットの数と位置
///
/// 篩型で絞らない: 数はどの値でも (置くだけ)
#[flux_rs::spec(fn((u32, u32)) -> Channel)]
const fn at((bits, shift): (u32, u32)) -> Channel {
    Channel { bits, shift }
}

/// 下の `bits` ビットを立てた値。
///
/// # 契約
/// - 後: 32 以上なら全てのビット @kani(ddraw_tints_keep_each_channel)
///
/// 篩型で絞らない: 数はどの値でも (全関数)
#[flux_rs::spec(fn(u32) -> u32)]
const fn ones(bits: u32) -> u32 {
    match u32::MAX.checked_shl(bits) {
        Some(rest) => !rest,
        None => u32::MAX,
    }
}

/// `from` ビットの色の値 `value` を `to` ビットにする。狭めるなら下のビットを捨て、広げるなら上から同じ並びを繰り返す。
///
/// # 契約
/// - 前: `value` は `from` ビットに収まる
/// - 後: `to` ビットに収まる値。0 は 0 に、全てのビットは全てのビットになる @kani(ddraw_tints_keep_each_channel) @test(sake::guests ddconvert::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (ずらして絞るだけ)
#[flux_rs::spec(fn(u32, u32, u32) -> u32)]
const fn widen(value: u32, from: u32, to: u32) -> u32 {
    if from == 0 {
        return 0;
    }
    let (mut wide, mut bits) = (value, from);
    while bits < to {
        wide = wide.unbounded_shl(from) | value;
        bits = bits.saturating_add(from);
    }
    wide.unbounded_shr(bits.saturating_sub(to)) & ones(to)
}

/// ある形式の画素を別の形式の画素へ変える規則。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tint {
    from: [Channel; 4],
    to: [Channel; 4],
    /// どの画素にも立てるビット (転送元に無い α)。
    fill: u32,
}

impl Tint {
    /// 16 ビットの画素の、下のバイトを赤、上のバイトを緑とする X8R8G8B8。表示の合成が A4R4G4B4 の面を読むとき (実機: guest/ddprimary.golden)。
    pub const HALVES: Tint = Tint { from: [at((8, 0)), at((8, 8)), at((0, 0)), at((0, 0))], to: [at((8, 16)), at((8, 8)), at((8, 0)), at((0, 0))], fill: 0 };

    /// 形式 `from` から形式 `to` への変換。
    ///
    /// 実機 (guest/ddconvert.golden・guest/ddcross.golden): 転送元に α が無ければ転送先の α は全て立つ。X1R5G5B5 から A1R5G5B5 だけは 0。
    /// 色に使わないビットは 0。
    ///
    /// # 契約
    /// - 拒む: どちらかが表示装置の変換しない形式なら `None`
    /// - 後: 二つの形式の変換 @test(sake::guests ddconvert::the_default_host_matches_windows) @test(sake::guests ddcross::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Format, Format) -> Option<Tint>)]
    #[must_use]
    pub const fn new(from: Format, to: Format) -> Option<Tint> {
        let (Some(source), Some(target)) = (channels(from), channels(to)) else { return None };
        let [.., opaque] = source;
        let [.., alpha] = target;
        let bare = opaque.bits == 0 && !matches!((from, to), (Format::Rgb555, Format::Argb1555));
        let fill = if bare { ones(alpha.bits).unbounded_shl(alpha.shift) } else { 0 };
        Some(Tint { from: source, to: target, fill })
    }

    /// 画素の値 `raw` を変える。
    ///
    /// # 契約
    /// - 後: 色ごとに [`widen`] した値 @kani(ddraw_tints_keep_each_channel) @test(sake::guests ddconvert::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 画素はどの値でも (ビットを動かすだけ)
    #[flux_rs::spec(fn(&Self, u32) -> u32)]
    #[must_use]
    pub fn apply(&self, raw: u32) -> u32 {
        let mut out = self.fill;
        for (from, to) in self.from.iter().zip(&self.to) {
            let value = raw.unbounded_shr(from.shift) & ones(from.bits);
            out |= widen(value, from.bits, to.bits).unbounded_shl(to.shift);
        }
        out
    }
}

/// 透かす転送元の画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// 全てのビットがこの値と同じ画素。
    Whole(u32),
    /// 表示装置の照らし方。
    Color {
        /// 比べる色のビット。
        mask: u32,
        /// 透かす色。どの画素とも合わないキーなら無い。
        value: Option<u32>,
        /// α のビット。α が 0 の画素は、色が何でも透ける。
        alpha: u32,
    },
}

impl Key {
    /// 表示装置が、キー `low` で透かす形式 `from` の画素。
    ///
    /// 実機 (guest/ddkeyed.golden): キーは転送元の形式ではなく、転送先のビット数で R5G6B5 か X8R8G8B8 として読まれ、
    /// 二つの色を 8 ビットに広げて比べる。A1R5G5B5 と A8R8G8B8 の α が 0 の画素は、いつも透ける。
    ///
    /// # 契約
    /// - 拒む: `from` が表示装置の変換しない形式なら `None`
    /// - 後: 8 ビットに広げた色がキーと同じ画素と、α が 0 の画素 @kani(ddraw_device_keys_match_one_color) @test(sake::guests ddkeyed::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: キーはどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Format, Format, u32) -> Option<Key>)]
    pub fn device(from: Format, onto: Format, low: u32) -> Option<Key> {
        let read = if onto.bytes() == 4 { Format::Rgb32 } else { Format::Rgb565 };
        let (source, keyed) = (channels(from)?, channels(read)?);
        let [.., opaque] = source;
        let mut value = Some(0);
        let mut mask = 0;
        for (place, key) in source.iter().zip(&keyed).take(3) {
            let wide = widen(low.unbounded_shr(key.shift) & ones(key.bits), key.bits, 8);
            let narrow = widen(wide, 8, place.bits);
            value = if widen(narrow, place.bits, 8) == wide { value.map(|color| color | narrow.unbounded_shl(place.shift)) } else { None };
            mask |= ones(place.bits).unbounded_shl(place.shift);
        }
        Some(Key::Color { mask, value, alpha: ones(opaque.bits).unbounded_shl(opaque.shift) })
    }

    /// 画素 `raw` が透けるか。
    ///
    /// # 契約
    /// - 後: 全ての値か色が同じか、α のある形式で α が 0 なら真 @kani(ddraw_device_keys_match_one_color)
    ///
    /// 篩型で絞らない: 画素はどの値でも (比べるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> bool)]
    pub fn drops(self, raw: u32) -> bool {
        match self {
            Key::Whole(key) => raw == key,
            Key::Color { mask, value, alpha } => value == Some(raw & mask) || alpha != 0 && raw & alpha == 0,
        }
    }
}
