//! SHA-1 と SHA-256 (FIPS 180-4) の四段と語の並び。意味は Arm の擬似コードの通り。32 ビットの語は下から 0 番。

use super::{Three, Two, pack, words};

/// SHA-1 の四段。`hash` は a から d、`e` は e の下位 32 ビット、`schedule` は段の定数を足した四つの語。
fn rounds(Three { d: hash, n: e, m: schedule }: Three, function: fn(u32, u32, u32) -> u32) -> u128 {
    let first = (words(hash), words(e)[0]);
    let (hash, _) = words(schedule).iter().fold(first, |([a, b, c, d], e), &word| {
        let e = e.wrapping_add(a.rotate_left(5)).wrapping_add(function(b, c, d)).wrapping_add(word);
        ([e, a, b.rotate_left(30), c], d)
    });
    pack(hash)
}

const fn choose(x: u32, y: u32, z: u32) -> u32 {
    ((y ^ z) & x) ^ z
}

const fn parity(x: u32, y: u32, z: u32) -> u32 {
    x ^ y ^ z
}

const fn majority(x: u32, y: u32, z: u32) -> u32 {
    (x & y) | ((x | y) & z)
}

/// SHA1C。
///
/// # 契約
/// - 後: 選ぶ関数の四段 @test(sake-arm64::arm64 crypto::sha1_of_abc_matches_fips_180)
#[must_use]
pub fn sha1_choose(registers: Three) -> u128 {
    rounds(registers, choose)
}

/// SHA1P。
///
/// # 契約
/// - 後: 偶奇の関数の四段 @test(sake-arm64::arm64 crypto::sha1_of_abc_matches_fips_180)
#[must_use]
pub fn sha1_parity(registers: Three) -> u128 {
    rounds(registers, parity)
}

/// SHA1M。
///
/// # 契約
/// - 後: 多数決の関数の四段 @test(sake-arm64::arm64 crypto::sha1_of_abc_matches_fips_180)
#[must_use]
pub fn sha1_majority(registers: Three) -> u128 {
    rounds(registers, majority)
}

/// SHA1H。上の 96 ビットは 0。
///
/// # 契約
/// - 後: 下の 32 ビットを左へ 30 回した値 @test(sake-arm64::arm64 crypto::sha1_of_abc_matches_fips_180)
#[must_use]
pub fn sha1_rotate(value: u128) -> u128 {
    u128::from(words(value)[0].rotate_left(30))
}

/// SHA1SU0。
///
/// # 契約
/// - 後: (next の下半分 : first の上半分) ^ first ^ last @test(sake-arm64::arm64 crypto::sha1_of_abc_matches_fips_180)
#[must_use]
pub const fn sha1_schedule0(Three { d: first, n: next, m: last }: Three) -> u128 {
    (first.wrapping_shr(64) | next.wrapping_shl(64)) ^ first ^ last
}

/// SHA1SU1。
///
/// # 契約
/// - 後: 語の並びの w[i] = rol(w[i-3] ^ w[i-8] ^ w[i-14] ^ w[i-16], 1) を仕上げた四つの語 @test(sake-arm64::arm64 crypto::sha1_of_abc_matches_fips_180)
#[must_use]
pub fn sha1_schedule1(Two { d: partial, n: last }: Two) -> u128 {
    let [a, b, c, d] = words(partial ^ last.wrapping_shr(32));
    let first = a.rotate_left(1);
    pack([first, b.rotate_left(1), c.rotate_left(1), d.rotate_left(1) ^ first.rotate_left(1)])
}

const fn big0(x: u32) -> u32 {
    x.rotate_right(2) ^ x.rotate_right(13) ^ x.rotate_right(22)
}

const fn big1(x: u32) -> u32 {
    x.rotate_right(6) ^ x.rotate_right(11) ^ x.rotate_right(25)
}

const fn small0(x: u32) -> u32 {
    x.rotate_right(7) ^ x.rotate_right(18) ^ x.wrapping_shr(3)
}

const fn small1(x: u32) -> u32 {
    x.rotate_right(17) ^ x.rotate_right(19) ^ x.wrapping_shr(10)
}

/// SHA-256 の四段。`low` は a から d、`high` は e から h。
fn rounds256(Three { d: low, n: high, m: schedule }: Three) -> (u128, u128) {
    let (low, high) = words(schedule).iter().fold((words(low), words(high)), |([a, b, c, d], [e, f, g, h]), &word| {
        let t = h.wrapping_add(big1(e)).wrapping_add(choose(e, f, g)).wrapping_add(word);
        ([t.wrapping_add(big0(a)).wrapping_add(majority(a, b, c)), a, b, c], [d.wrapping_add(t), e, f, g])
    });
    (pack(low), pack(high))
}

/// SHA256H。
///
/// # 契約
/// - 後: 四段の後の a から d @test(sake-arm64::arm64 crypto::sha256_of_abc_matches_fips_180)
#[must_use]
pub fn sha256_low(registers: Three) -> u128 {
    rounds256(registers).0
}

/// SHA256H2。
///
/// # 契約
/// - 後: 四段の後の e から h @test(sake-arm64::arm64 crypto::sha256_of_abc_matches_fips_180)
#[must_use]
pub fn sha256_high(Three { d: high, n: low, m: schedule }: Three) -> u128 {
    rounds256(Three { d: low, n: high, m: schedule }).1
}

/// SHA256SU0。
///
/// # 契約
/// - 後: w[i-16] に sigma0(w[i-15]) を足した四つの語 @test(sake-arm64::arm64 crypto::sha256_of_abc_matches_fips_180)
#[must_use]
pub fn sha256_schedule0(Two { d: first, n: next }: Two) -> u128 {
    let [a, b, c, d] = words(first);
    let e = words(next)[0];
    pack([a.wrapping_add(small0(b)), b.wrapping_add(small0(c)), c.wrapping_add(small0(d)), d.wrapping_add(small0(e))])
}

/// SHA256SU1。
///
/// # 契約
/// - 後: 語の並びに w[i-7] と sigma1(w[i-2]) を足した四つの語 @test(sake-arm64::arm64 crypto::sha256_of_abc_matches_fips_180)
#[must_use]
pub fn sha256_schedule1(Three { d: partial, n: middle, m: last }: Three) -> u128 {
    let [a, b, c, d] = words(partial);
    let [_, m1, m2, m3] = words(middle);
    let [l0, _, l2, l3] = words(last);
    let first = a.wrapping_add(m1).wrapping_add(small1(l2));
    let second = b.wrapping_add(m2).wrapping_add(small1(l3));
    pack([first, second, c.wrapping_add(m3).wrapping_add(small1(first)), d.wrapping_add(l0).wrapping_add(small1(second))])
}
