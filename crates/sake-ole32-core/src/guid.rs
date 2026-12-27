//! GUID と文字列の読み書き。
//!
//! ole32 の `CLSIDFromString`・`IIDFromString`・`StringFromGUID2` と、rpcrt4 の `UuidToString`・`UuidFromString` が同じものを使う。
//! 答えは Windows 実機 (guest/guidtext.golden・guest/clsidole.golden・guest/uuid.golden) で測った。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 波括弧の GUID の長さ。
pub const BRACED_LEN: usize = 38;

/// `{`。
pub const OPEN: u16 = 0x7B;

/// `}`。
pub const CLOSE: u16 = 0x7D;

/// `-`。
pub const DASH: u16 = 0x2D;

/// クラスの GUID (メモリの並び)。
pub type Clsid = [u8; 16];

/// 終わりの 0 を含む文字列の長さ (単位の数)。
pub const TEXT_UNITS: usize = BRACED_LEN + 1;

/// 波括弧の無い文字列の長さ (終わりの 0 を含まない)。
pub const PLAIN_LEN: usize = BRACED_LEN - 2;

/// 終わりの 0 を含む文字列の長さ (StringFromGUID2 の答え)。
pub const TEXT_COUNT: u32 = 39;

/// 終わりの 0 を含む文字列のバイトの数。
pub const TEXT_BYTES: u32 = 78;

const _: () = assert!(TEXT_UNITS == 39, "TEXT_COUNT と TEXT_BYTES は TEXT_UNITS から決まる");

/// 文字の並びの順の、GUID のバイトの位置 (`None` は `-`)。
const ORDER: [Option<usize>; 20] = [
    Some(3), Some(2), Some(1), Some(0), None, Some(5), Some(4), None, Some(7), Some(6), None, Some(8), Some(9), None, Some(10), Some(11), Some(12), Some(13), Some(14), Some(15),
];

/// 波括弧の GUID を読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Braced {
    /// 読めた GUID (読めていない所は 0)。
    pub id: Clsid,
    /// 出力先へ書く先頭のバイト数。
    pub written: usize,
    /// 全体が正しい形か。
    pub whole: bool,
}

/// 十六進の一桁。
///
/// # 契約
/// - 拒む: 0-9・A-F・a-f でなければ `None`
/// - 後: 桁の値 (16 未満) @kani(ole_clsid_hex_digit)
///
/// 篩型で絞らない: 単位はどの値でも (桁でなければ `None`)
fn digit(unit: u16) -> Option<u32> {
    char::from(u8::try_from(unit).ok()?).to_digit(16)
}

/// `text` の `start` から `len` 桁までの十六進の値と、続いた桁の数。
///
/// # 契約
/// - 後: 桁でない所か `len` 桁で止まり、そこまでの値 (最後の 8 桁) と桁の数 (`len` 以下) @kani(ole_clsid_braced)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は桁でないのと同じ)
fn digits(text: &[u16], start: usize, len: usize) -> (u32, usize) {
    let mut value = 0u32;
    for count in 0..len {
        let Some(next) = text.get(start.saturating_add(count)).copied().and_then(digit) else {
            return (value, count);
        };
        value = value.wrapping_shl(4) | next;
    }
    (value, len)
}

/// `text` の `start` からの `len` 桁の部品の値。`dash` なら直後の `-` まで要る。
///
/// # 契約
/// - 拒む: 桁が足りないか、要る `-` が無ければ `None`
/// - 後: 部品の値 @kani(ole_clsid_braced)
///
/// 篩型で絞らない: 切れ端と位置はどの値でも (外は桁でないのと同じ)
fn part(text: &[u16], start: usize, len: usize, dash: bool) -> Option<u32> {
    let (value, count) = digits(text, start, len);
    let closed = !dash || text.get(start.saturating_add(len)) == Some(&DASH);
    (count == len && closed).then_some(value)
}

/// Data1 の後の部品 (文字の位置、桁の数、直後に `-` が要るか、GUID のバイトの位置)。
const PARTS: [(usize, usize, bool, usize); 10] = [
    (10, 4, true, 4),
    (15, 4, true, 6),
    (20, 2, false, 8),
    (22, 2, true, 9),
    (25, 2, false, 10),
    (27, 2, false, 11),
    (29, 2, false, 12),
    (31, 2, false, 13),
    (33, 2, false, 14),
    (35, 2, false, 15),
];

/// `{` で始まる文字列 (終わりの 0 を含まない) を GUID として読む。
///
/// Windows は部品ごとに出力先へ書く。Data1 は桁の途中で止まってもそこまでの値を書き、他の部品は桁が揃って (要る `-` も
/// あって) から書く。閉じる `}` と文字列の終わりは最後に確かめるので、そこだけ違う文字列は 16 バイトを全て書いて失敗する。
///
/// # 契約
/// - 後: `written` は 4・6・8〜16 のどれかで、`id` の先頭 `written` バイトが読めた部品。`whole` なら `written` は 16 @test(sake::guests clsidprog::the_default_host_matches_windows) @kani(ole_clsid_braced)
///
/// 篩型で絞らない: 切れ端はどの長さでも (外は桁でないのと同じ)
#[must_use]
pub fn braced(text: &[u16]) -> Braced {
    let mut id = [0u8; 16];
    let (first, count) = digits(text, 1, 8);
    put(&mut id, 0, &first.to_le_bytes());
    if count != 8 || text.get(9) != Some(&DASH) {
        return Braced { id, written: 4, whole: false };
    }
    for (start, len, dash, at) in PARTS {
        let Some(value) = part(text, start, len, dash) else {
            return Braced { id, written: at, whole: false };
        };
        let bytes = value.to_le_bytes();
        for (slot, byte) in id.iter_mut().skip(at).zip(bytes.iter().take(len / 2)) {
            *slot = *byte;
        }
    }
    Braced { id, written: 16, whole: text.len() == BRACED_LEN && text.get(BRACED_LEN - 1) == Some(&CLOSE) }
}

/// `id` の `at` から `bytes` を写す (収まらなければ何もしない)。
///
/// # 契約
/// - 後: 収まれば `at` からの並びが `bytes` @kani(ole_clsid_braced)
/// - 変える: id
#[flux_rs::spec(fn(&mut Clsid, usize, &[u8]))]
fn put(id: &mut Clsid, at: usize, bytes: &[u8]) {
    if let Some(slot) = id.get_mut(at..at.saturating_add(bytes.len())) {
        slot.copy_from_slice(bytes);
    }
}

/// 十六進の一桁 `nibble` (下位の 4 ビット) の大文字。
///
/// # 契約
/// - 後: 0 から 9 は `0`-`9`、10 から 15 は `A`-`F` @kani(ole_guid_text_reads_back)
///
/// 篩型で絞らない: 上位のビットは見ない
fn hex_unit(nibble: u8) -> u16 {
    let low = u16::from(nibble & 0x0F);
    low.saturating_add(if low < 10 { 0x30 } else { 0x37 })
}

/// GUID `id` の波括弧の文字列と終わりの 0。
///
/// # 契約
/// - 後: `{8-4-4-4-12}` の大文字の十六進と終わりの 0。[`braced`] が元の `id` に読み戻す @test(sake::guests guidtext::the_default_host_matches_windows) @kani(ole_guid_text_reads_back)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[must_use]
pub fn text_of(id: &Clsid) -> [u16; TEXT_UNITS] {
    let mut text = [0u16; TEXT_UNITS];
    let mut units = text.iter_mut();
    let mut push = |unit: u16| {
        if let Some(slot) = units.next() {
            *slot = unit;
        }
    };
    push(OPEN);
    for place in ORDER {
        match place.and_then(|at| id.get(at)) {
            Some(byte) => {
                push(hex_unit(byte >> 4));
                push(hex_unit(*byte));
            }
            None => push(DASH),
        }
    }
    push(CLOSE);
    text
}

/// GUID `id` の波括弧の文字列と終わりの 0 の、ゲストのメモリの並び。
///
/// # 契約
/// - 後: [`text_of`] の単位の下位のバイトから並べた 78 バイト @test(sake::guests guidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (写すだけ)
#[must_use]
pub fn text_bytes(id: &Clsid) -> Vec<u8> {
    text_of(id).iter().flat_map(|unit| unit.to_le_bytes()).collect()
}

/// GUID `id` の波括弧の無い小文字の文字列と終わりの 0 (rpcrt4 の UuidToString)。
///
/// # 契約
/// - 後: [`text_of`] の波括弧の中の 36 字の小文字と 0。[`plain_id`] が元の `id` に読み戻す @kani(ole_plain_text_reads_back) @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: バイトはどの値でも (桁に分けるだけ)
#[must_use]
pub fn plain_text(id: &Clsid) -> [u8; PLAIN_LEN + 1] {
    let braced = text_of(id);
    let mut text = [0u8; PLAIN_LEN + 1];
    for at in 0..PLAIN_LEN {
        if let (Some(slot), Some(unit)) = (text.get_mut(at), braced.get(at.saturating_add(1))) {
            let [low, _] = unit.to_le_bytes();
            *slot = low.to_ascii_lowercase();
        }
    }
    text
}

/// 文字列の一単位の幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Width {
    /// 一バイト (A の関数)。
    Narrow,
    /// 二バイト (W の関数)。
    Wide,
}

/// [`plain_text`] を幅 `width` の単位で並べた、ゲストのブロックの中身。
#[must_use]
pub fn plain_block(id: &Clsid, width: Width) -> Vec<u8> {
    let text = plain_text(id);
    match width {
        Width::Narrow => text.to_vec(),
        Width::Wide => text.iter().flat_map(|unit| [*unit, 0]).collect(),
    }
}

/// 波括弧の無い文字列 `text` (終わりの 0 を含まない) の GUID (rpcrt4 の UuidFromString)。
///
/// # 契約
/// - 拒む: `8-4-4-4-12` の 36 字の十六進でなければ `None`
/// - 後: 大文字と小文字を区別せずに読んだ GUID @kani(ole_plain_text_reads_back) @test(sake::guests uuid::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (長さを確かめる)
#[must_use]
pub fn plain_id(text: &[u16]) -> Option<Clsid> {
    if text.len() != PLAIN_LEN {
        return None;
    }
    let mut units = [CLOSE; BRACED_LEN];
    *units.first_mut()? = OPEN;
    for (slot, unit) in units.iter_mut().skip(1).zip(text) {
        *slot = *unit;
    }
    let read = braced(&units);
    read.whole.then_some(read.id)
}

/// 入れ物の大きさ `capacity` (単位の数) に文字列が収まるか。
///
/// # 契約
/// - 後: 39 以上なら真 (負は偽) @kani(ole_guid_text_capacity)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[must_use]
pub const fn holds_text(capacity: i32) -> bool {
    capacity >= TEXT_COUNT.cast_signed()
}

/// 二つの GUID が同じかの BOOL。
///
/// # 契約
/// - 後: 16 バイトの全てが同じなら 1、一つでも違えば 0 @kani(ole_guid_equality)
///
/// 篩型で絞らない: バイトはどの値でも (比べるだけ)
#[must_use]
pub fn equality(left: &Clsid, right: &Clsid) -> u32 {
    u32::from(left == right)
}
