//! SID の文字 (ConvertSidToStringSid・ConvertStringSidToSid) の読み書き。
//!
//! 文字は `S-版-権限-部分-部分...` か、2 文字の短い名前 (`BA` など)。読み方は Windows 実機 (guest/sids.golden の parse と
//! guest/sidtext.golden) のとおり: 数は 10 進か 0x の 16 進で、部分は 32 ビットを超えれば 0xFFFFFFFF に止まり、版は 255 まで、
//! 権限は 48 ビットまで。部分の後に `)`・`,`・`;` があれば失敗だが、受け取り先へ NULL を書く。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};

use super::{HEAD, REVISION};
use crate::account::MACHINE_SID;

/// 版・権限・部分の区切り。
const DASH: u16 = 0x2D;
/// 記述子の文字の中で SID の後に来る文字 (`)`・`,`・`;`)。
const ENDINGS: [u16; 3] = [0x29, 0x2C, 0x3B];
/// 権限の上限 (48 ビット)。
const MOST_AUTHORITY: u64 = 0xFFFF_FFFF_FFFF;

/// 短い名前の SID。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Alias {
    /// いつも同じ SID (権限の最後のバイトと部分)。
    Fixed(u8, &'static [u32]),
    /// 機械の SID の後に、この部分を足した SID。
    Machine(u32),
}

/// 短い名前 (guest/sidtext.golden の alias。領域に入っていない機械が受け付ける全て)。
static ALIASES: [([u8; 2], Alias); 53] = [
    (*b"AA", Alias::Fixed(5, &[32, 579])),
    (*b"AC", Alias::Fixed(15, &[2, 1])),
    (*b"AN", Alias::Fixed(5, &[7])),
    (*b"AO", Alias::Fixed(5, &[32, 548])),
    (*b"AS", Alias::Fixed(18, &[1])),
    (*b"AU", Alias::Fixed(5, &[11])),
    (*b"BA", Alias::Fixed(5, &[32, 544])),
    (*b"BG", Alias::Fixed(5, &[32, 546])),
    (*b"BO", Alias::Fixed(5, &[32, 551])),
    (*b"BU", Alias::Fixed(5, &[32, 545])),
    (*b"CD", Alias::Fixed(5, &[32, 574])),
    (*b"CG", Alias::Fixed(3, &[1])),
    (*b"CO", Alias::Fixed(3, &[0])),
    (*b"CY", Alias::Fixed(5, &[32, 569])),
    (*b"ED", Alias::Fixed(5, &[9])),
    (*b"ER", Alias::Fixed(5, &[32, 573])),
    (*b"ES", Alias::Fixed(5, &[32, 576])),
    (*b"HA", Alias::Fixed(5, &[32, 578])),
    (*b"HI", Alias::Fixed(16, &[12288])),
    (*b"HO", Alias::Fixed(5, &[32, 584])),
    (*b"IS", Alias::Fixed(5, &[32, 568])),
    (*b"IU", Alias::Fixed(5, &[4])),
    (*b"LA", Alias::Machine(500)),
    (*b"LG", Alias::Machine(501)),
    (*b"LS", Alias::Fixed(5, &[19])),
    (*b"LU", Alias::Fixed(5, &[32, 559])),
    (*b"LW", Alias::Fixed(16, &[4096])),
    (*b"ME", Alias::Fixed(16, &[8192])),
    (*b"MP", Alias::Fixed(16, &[8448])),
    (*b"MS", Alias::Fixed(5, &[32, 577])),
    (*b"MU", Alias::Fixed(5, &[32, 558])),
    (*b"NO", Alias::Fixed(5, &[32, 556])),
    (*b"NS", Alias::Fixed(5, &[20])),
    (*b"NU", Alias::Fixed(5, &[2])),
    (*b"OW", Alias::Fixed(3, &[4])),
    (*b"PO", Alias::Fixed(5, &[32, 550])),
    (*b"PS", Alias::Fixed(5, &[10])),
    (*b"PU", Alias::Fixed(5, &[32, 547])),
    (*b"RA", Alias::Fixed(5, &[32, 575])),
    (*b"RC", Alias::Fixed(5, &[12])),
    (*b"RD", Alias::Fixed(5, &[32, 555])),
    (*b"RE", Alias::Fixed(5, &[32, 552])),
    (*b"RM", Alias::Fixed(5, &[32, 580])),
    (*b"RU", Alias::Fixed(5, &[32, 554])),
    (*b"SH", Alias::Fixed(5, &[32, 585])),
    (*b"SI", Alias::Fixed(16, &[16384])),
    (*b"SO", Alias::Fixed(5, &[32, 549])),
    (*b"SS", Alias::Fixed(18, &[2])),
    (*b"SU", Alias::Fixed(5, &[6])),
    (*b"SY", Alias::Fixed(5, &[18])),
    (*b"UD", Alias::Fixed(5, &[84, 0, 0, 0, 0, 0])),
    (*b"WD", Alias::Fixed(1, &[0])),
    (*b"WR", Alias::Fixed(5, &[33])),
];

/// 文字を読んだ答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Parsed {
    /// SID のバイト。
    Sid(Vec<u8>),
    /// SID の文字でない。
    Refused,
    /// SID の文字の後に、記述子の区切りの文字が続く。受け取り先へ NULL を書く。
    Cleared,
}

/// 部分の並び `parts` の SID のバイト。
///
/// # 契約
/// - 拒む: 部分が 255 個を超えれば `None`
/// - 後: 版・部分の数・権限 (大きい桁から 6 バイト)・部分 (小さい桁から) の並び @kani(sid_text_bytes) @test(sake::guests sids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの長さでも (並べるだけ)
fn bytes_of(revision: u8, authority: u64, parts: &[u32]) -> Option<Vec<u8>> {
    let [_, _, a0, a1, a2, a3, a4, a5] = authority.to_be_bytes();
    let mut bytes = vec![revision, u8::try_from(parts.len()).ok()?, a0, a1, a2, a3, a4, a5];
    for part in parts {
        bytes.extend_from_slice(&part.to_le_bytes());
    }
    Some(bytes)
}

/// 単位 `unit` の、`hex` なら 16 進、でなければ 10 進の桁の値。
///
/// # 契約
/// - 拒む: 桁でなければ `None` (全角でない他の文字体系の数字も)
/// - 後: 0〜9 と全角の ０〜９、16 進なら A〜F と a〜f の値 @kani(sid_text_digits) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
fn digit(unit: u16, hex: bool) -> Option<u8> {
    let from = match unit {
        0x30..=0x39 => 0x30,
        0xFF10..=0xFF19 => 0xFF10,
        0x41..=0x46 if hex => 0x37,
        0x61..=0x66 if hex => 0x57,
        _ => return None,
    };
    u8::try_from(unit.wrapping_sub(from)).ok()
}

/// `units` が 16 進の印 (0x か 0X) で始まるか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 0 の後が x か X なら真 @kani(sid_text_numbers)
///
/// 篩型で絞らない: 切れ端はどの長さでも (先頭を見るだけ)
fn marked(units: &[u16]) -> bool {
    units.first() == Some(&0x30) && matches!(units.get(1), Some(0x58 | 0x78))
}

/// `units` の先頭の数と、その後の並び。`sixteen` なら印が無くても 16 進で読む。
///
/// # 契約
/// - 拒む: 桁が一つも無ければ `None`
/// - 後: `sixteen` か、0x か 0X で始まれば 16 進、でなければ 10 進の値 (64 ビットを超えれば上限に止まる) と、桁の後の並び @kani(sid_text_numbers) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (前から読むだけ)
fn number(units: &[u16], sixteen: bool) -> Option<(u64, &[u16])> {
    let marked = marked(units);
    let hex = sixteen || marked;
    let mut rest = if marked { units.get(2..).absent_default(Absent::PastEnd) } else { units };
    let base = if hex { 16 } else { 10 };
    let mut value = 0u64;
    let mut read = false;
    while let Some((unit, tail)) = rest.split_first() {
        let Some(digit) = digit(*unit, hex) else { break };
        value = value.saturating_mul(base).saturating_add(u64::from(digit));
        read = true;
        rest = tail;
    }
    if read { Some((value, rest)) } else { None }
}

/// `units` の先頭の `-` の後の数と、その後の並び。
///
/// # 契約
/// - 拒む: `-` で始まらないか、後に数が無ければ `None`
/// - 後: [`number`] の値と並び @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (前から読むだけ)
fn dashed(units: &[u16], sixteen: bool) -> Option<(u64, &[u16])> {
    if units.first() != Some(&DASH) {
        return None;
    }
    number(units.get(1..)?, sixteen)
}

/// 部分の値 `value` (32 ビットを超えれば上限に止まる)。
///
/// # 契約
/// - 拒む: なし
/// - 後: 32 ビットに収まればその値、超えれば 0xFFFFFFFF @kani(sid_text_digits) @test(sake::guests sids::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどの値でも (上限で止めるだけ)
const fn saturated(value: u64) -> u32 {
    let [a, b, c, d, e, f, g, h] = value.to_le_bytes();
    if u32::from_le_bytes([e, f, g, h]) == 0 { u32::from_le_bytes([a, b, c, d]) } else { u32::MAX }
}

/// 短い名前 `first`・`second` の SID のバイト。
///
/// # 契約
/// - 拒む: 短い名前でなければ `None`
/// - 後: 表の SID (大文字と小文字を区別しない) @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 単位はゲストの値で、u16 の全ての値をとる
fn alias(first: u16, second: u16) -> Option<Vec<u8>> {
    let name = [u8::try_from(first).ok()?.to_ascii_uppercase(), u8::try_from(second).ok()?.to_ascii_uppercase()];
    for (known, sid) in &ALIASES {
        if *known == name {
            return match *sid {
                Alias::Fixed(authority, parts) => bytes_of(REVISION, u64::from(authority), parts),
                Alias::Machine(part) => {
                    let [kind, a, b, c] = MACHINE_SID;
                    bytes_of(REVISION, 5, &[kind, a, b, c, part])
                }
            };
        }
    }
    None
}

/// `S-版-権限` の後の、`-` で始まる部分の並びを読む。
///
/// # 契約
/// - 拒む: なし
/// - 後: 終わりまで `-` と数の組が一つ以上なら SID。数の後が `)`・`,`・`;` なら `Cleared`、他は `Refused` @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (前から読むだけ)
fn parse_parts(revision: u8, authority: u64, units: &[u16], sixteen: bool) -> Parsed {
    let mut parts = Vec::new();
    let mut rest = units;
    while rest.first() == Some(&DASH) {
        let Some((part, next)) = dashed(rest, sixteen) else { return Parsed::Refused };
        parts.push(saturated(part));
        rest = next;
    }
    if parts.is_empty() {
        return Parsed::Refused;
    }
    if let Some(after) = rest.first() {
        return if ENDINGS.contains(after) { Parsed::Cleared } else { Parsed::Refused };
    }
    match bytes_of(revision, authority, &parts) {
        Some(bytes) => Parsed::Sid(bytes),
        None => Parsed::Refused,
    }
}

/// SID の文字 `units` を読む。
///
/// # 契約
/// - 拒む: なし
/// - 後: 2 文字は短い名前、他は `S` か `s` と `-` の後の版 (255 まで)・権限 (48 ビットまで)・部分 ([`parse_parts`])。どれでもなければ `Refused` @test(sake::guests sids::the_default_host_matches_windows) @test(sake::guests sidtext::the_default_host_matches_windows)
///
/// 篩型で絞らない: 切れ端はどの長さでも (前から読むだけ)
#[must_use]
pub fn parse(units: &[u16]) -> Parsed {
    if let [first, second] = units {
        return match alias(*first, *second) {
            Some(bytes) => Parsed::Sid(bytes),
            None => Parsed::Refused,
        };
    }
    if !matches!(units.first(), Some(0x53 | 0x73)) {
        return Parsed::Refused;
    }
    // 版を 0x で書くと、後の数は印が無くても 16 進になる (権限の 0x は権限だけ)。
    let sixteen = marked(units.get(2..).absent_default(Absent::PastEnd));
    let Some((revision, rest)) = dashed(units.get(1..).absent_default(Absent::PastEnd), sixteen) else { return Parsed::Refused };
    let Ok(revision) = u8::try_from(revision) else { return Parsed::Refused };
    let Some((authority, rest)) = dashed(rest, sixteen) else { return Parsed::Refused };
    if authority > MOST_AUTHORITY {
        return Parsed::Refused;
    }
    parse_parts(revision, authority, rest, sixteen)
}

/// 正しい SID のバイト `sid` の文字。
///
/// # 契約
/// - 拒む: なし
/// - 後: `S-1-` と、権限 (32 ビットを超えれば 0x の大文字の 16 進、でなければ 10 進) と、部分ごとの `-` と 10 進 @test(sake::guests sids::the_default_host_matches_windows)
///
/// 篩型で絞らない: SID はゲストのメモリのもので、どの長さでも (前から読むだけ)
#[must_use]
pub fn text_of(sid: &[u8]) -> String {
    let mut authority = 0u64;
    for byte in sid.iter().take(HEAD).skip(2) {
        authority = authority.wrapping_mul(0x100).wrapping_add(u64::from(*byte));
    }
    let mut text = if u32::try_from(authority).is_ok() { format!("S-1-{authority}") } else { format!("S-1-0x{authority:X}") };
    for part in sid.get(HEAD..).absent_default(Absent::PastEnd).as_chunks::<4>().0 {
        text.push_str(&format!("-{}", u32::from_le_bytes(*part)));
    }
    text
}

