//! 塊の RTS0 の部分: 根の署名の語の並び。番地は部分の先頭から数える。
//!
//! 頭の 6 語 (版・パラメーターの数と番地・サンプラーの数と番地・旗)、パラメーターの頭 (種類・段・中身の番地) の並び、中身
//! (表は範囲の数と番地の後にその範囲) の並び、サンプラーの並び。

use crate::win::dxbc::intact;

use super::desc::{bytes_of, range_words};
use super::verify::Verified;
use super::{Body, DESCRIPTOR_UNFLAGGED, Descriptor, Parameter, Range, Root, Sampler, Version};

/// 部分の名前。
pub(in crate::win::d3d12) const TAG: [u8; 4] = *b"RTS0";
/// 頭の語の数。
const HEADER_WORDS: u32 = 6;
/// 頭の大きさ。
const HEADER_LEN: u32 = 24;
/// パラメーターの頭の語の数。
const PARAMETER_WORDS: u32 = 3;
/// パラメーターの頭の大きさ。
const PARAMETER_LEN: u32 = 12;
/// D3D12_ROOT_PARAMETER_TYPE_DESCRIPTOR_TABLE。
const TABLE: u32 = 0;
/// D3D12_ROOT_PARAMETER_TYPE_32BIT_CONSTANTS。
const CONSTANTS: u32 = 1;
/// 読むときに落とす根の旗。
const DROPPED_FLAG: u32 = 0x8000_0000;
/// 全てのバイトがこれ以下の同じ値の計算値は確かめない。
const UNCHECKED: u8 = 2;

/// 検査を通った記述 `root` を版 `version` の RTS0 にする。
///
/// # 契約
/// - 拒む: 部分の大きさが 32 ビットに収まらなければ `None`
/// - 後: 版 1.0 は記述子と範囲の旗を、1.1 まではサンプラーの旗を書かない。範囲の旗は位置の前 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 検査を通った記述はどれでも
#[flux_rs::spec(fn(&Verified, Version) -> Option<Vec<u8>>)]
pub(in crate::win::d3d12) fn encode(root: &Verified, version: Version) -> Option<Vec<u8>> {
    let root = root.root();
    let count = u32::try_from(root.parameters.len()).ok()?;
    let samplers = u32::try_from(root.samplers.len()).ok()?;
    let start = count.checked_mul(PARAMETER_WORDS)?.checked_add(HEADER_WORDS)?;
    let mut heads = Vec::new();
    let mut bodies = Vec::new();
    for parameter in &root.parameters {
        let at = address(start, bodies.len())?;
        let kind = body_words(&parameter.body, version, at, &mut bodies)?;
        heads.extend([kind, parameter.visibility, at]);
    }
    let sampler_at = address(start, bodies.len())?;
    let mut words = vec![version.number(), count, HEADER_LEN, samplers, sampler_at, root.flags];
    words.append(&mut heads);
    words.append(&mut bodies);
    for sampler in &root.samplers {
        words.extend(sampler.words());
        if version.sampler_flagged() {
            words.push(sampler.flags);
        }
    }
    Some(bytes_of(&words))
}

/// 語 `start` から `after` 語先のバイトの番地。
///
/// # 契約
/// - 拒む: 32 ビットに収まらなければ `None`
/// - 後: 語の番号の 4 倍 @test(sake::guests d3d12root::the_default_host_matches_windows)
///
/// 篩型で絞らない: 長さはどの値でも (確かめるだけ)
#[flux_rs::spec(fn(u32, usize) -> Option<u32>)]
fn address(start: u32, after: usize) -> Option<u32> {
    u32::try_from(after).ok()?.checked_add(start)?.checked_mul(4)
}

/// パラメーターの中身 `body` の語を `out` に足し、種類の番号を返す。`at` は中身の番地。
///
/// # 契約
/// - 拒む: 範囲の数か番地が 32 ビットに収まらなければ `None`
/// - 後: 表は範囲の数と、中身のすぐ後の範囲の番地と、範囲の並び @test(sake::guests d3d12root::the_default_host_matches_windows)
/// - 変える: out
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 欄はどの値でも (写すだけ)
#[flux_rs::spec(fn(&Body, Version, u32, &mut Vec<u32>) -> Option<u32>)]
fn body_words(body: &Body, version: Version, at: u32, out: &mut Vec<u32>) -> Option<u32> {
    Some(match body {
        Body::Table(ranges) => {
            let count = u32::try_from(ranges.len()).ok()?;
            let first = at.checked_add(8)?;
            out.extend([count, first]);
            for range in ranges {
                range_words(range, version, out);
            }
            TABLE
        }
        Body::Constants { reg, space, count } => {
            out.extend([*reg, *space, *count]);
            CONSTANTS
        }
        Body::Descriptor { kind, reg, space, flags } => {
            out.extend([*reg, *space]);
            if version.flagged() {
                out.push(*flags);
            }
            kind.number()
        }
    })
}

/// 塊を読めない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::d3d12) enum Unread {
    /// 入口が拒む。
    Refused,
    /// 並びが部分の外にあり、Windows は確かめずに読んで落ちる。
    Outside,
}

/// 入れ物 `container` の部分を読む窓。番地は部分の先頭 `base` に 32 ビットで足し、あふれれば巡る。
#[derive(Clone, Copy, Debug)]
struct Window<'a> {
    /// 入れ物。
    container: &'a [u8],
    /// 部分の先頭 (入れ物の中)。
    base: u32,
    /// 部分の先頭のゲストの番地。
    place: u32,
    /// 部分の大きさ。
    size: u32,
}

impl Window<'_> {
    /// 部分の中の番地 `at` から `len` バイトの終わりが、部分の終わりを越えないか (ゲストの番地で比べるので、32 ビットで巡って部分の前に出た終わりは越えない)。
    ///
    /// # 契約
    /// - 後: 巡った終わりの番地が部分の終わりの番地以下なら真 @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (確かめるだけ)
    #[flux_rs::spec(fn(&Self, u32, u32) -> bool)]
    const fn holds(&self, at: u32, len: u32) -> bool {
        self.place.wrapping_add(at).wrapping_add(len) <= self.place.wrapping_add(self.size)
    }

    /// 部分の中の番地 `at` の語。
    ///
    /// # 契約
    /// - 拒む: 入れ物の外なら [`Unread::Outside`]
    /// - 後: 小さい桁からの 4 バイト。番地は揃っていなくてもよい @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (確かめるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<u32, Unread>)]
    fn word(&self, at: u32) -> Result<u32, Unread> {
        let start = crate::guest::host_len(self.base.wrapping_add(at));
        let bytes = self.container.get(start..).and_then(<[u8]>::first_chunk).ok_or(Unread::Outside)?;
        Ok(u32::from_le_bytes(*bytes))
    }

    /// 番地 `at` からの `N` 語。
    ///
    /// # 契約
    /// - 拒む: 入れ物の外なら [`Unread::Outside`]
    /// - 後: 続きの語 @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (確かめるだけ)
    #[flux_rs::spec(fn(&Self, u32) -> Result<[u32; _], Unread>)]
    fn words<const N: usize>(&self, at: u32) -> Result<[u32; N], Unread> {
        let mut words = [0; N];
        let mut next = at;
        for word in &mut words {
            *word = self.word(next)?;
            next = next.wrapping_add(4);
        }
        Ok(words)
    }

    /// 番地 `at` から `each` バイトが `count` 個並ぶ所の番地。
    ///
    /// # 契約
    /// - 拒む: 大きさが 32 ビットに収まらないか部分に収まらなければ `None`
    /// - 後: 番地の並び @test(sake::guests d3d12back::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地と数はどの値でも (確かめるだけ)
    #[flux_rs::spec(fn(&Self, u32, u32, u32) -> Option<Vec<u32>>)]
    fn rows(&self, at: u32, count: u32, each: u32) -> Option<Vec<u32>> {
        let len = count.checked_mul(each)?;
        if !self.holds(at, len) {
            return None;
        }
        let mut rows = Vec::new();
        let mut next = at;
        for _ in 0..count {
            rows.push(next);
            next = next.wrapping_add(each);
        }
        Some(rows)
    }
}

/// ゲストの番地 `data` にある塊 `container` の根の署名を読む。
///
/// # 契約
/// - 拒む: 入れ物か RTS0 が壊れていれば [`Unread::Refused`]。一つ以上のパラメーターの頭の並びが部分の外なら [`Unread::Outside`]
/// - 後: 塊の版と記述。根の旗の 31 番のビットは落とす。値の検査はしない。版 1.0 の範囲と記述子には 1.1 の意味の旗を付ける @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// 篩型で絞らない: 塊はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&[u8], u32) -> Result<(Version, Root<Body>), Unread>)]
pub(in crate::win::d3d12) fn decode(container: &[u8], data: u32) -> Result<(Version, Root<Body>), Unread> {
    let window = part(container, data).ok_or(Unread::Refused)?;
    if window.size < HEADER_LEN {
        return Err(Unread::Refused);
    }
    let [number, count, heads, samplers, sampler_at, flags] = window.words(0)?;
    let version = Version::of(number).ok_or(Unread::Refused)?;
    let mut parameters = Vec::new();
    let outside = if count == 0 { Unread::Refused } else { Unread::Outside };
    for at in window.rows(heads, count, PARAMETER_LEN).ok_or(outside)? {
        let [kind, visibility, body] = window.words(at)?;
        parameters.push(Parameter { visibility, body: body_of(&window, version, kind, body)? });
    }
    let mut found = Vec::new();
    for at in window.rows(sampler_at, samplers, version.sampler_len()).ok_or(Unread::Refused)? {
        let flags = if version.sampler_flagged() { window.word(at.wrapping_add(52))? } else { 0 };
        found.push(Sampler::of(window.words(at)?, flags));
    }
    Ok((version, Root { parameters, samplers: found, flags: flags & !DROPPED_FLAG }))
}

/// 番地 `at` の、種類 `kind` のパラメーターの中身。
///
/// # 契約
/// - 拒む: 知らない種類か、中身が部分に収まらなければ [`Unread::Refused`]
/// - 後: 中身。範囲が 0 個の表は範囲の番地を見ない @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地と種類はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(&Window, Version, u32, u32) -> Result<Body, Unread>)]
fn body_of(window: &Window<'_>, version: Version, kind: u32, at: u32) -> Result<Body, Unread> {
    let len = match kind {
        TABLE => 8,
        CONSTANTS => 12,
        _ if version.flagged() => 12,
        _ => 8,
    };
    if !window.holds(at, len) {
        return Err(Unread::Refused);
    }
    let kind = match kind {
        TABLE => return Ok(Body::Table(ranges_of(window, version, at)?)),
        CONSTANTS => {
            let [reg, space, count] = window.words(at)?;
            return Ok(Body::Constants { reg, space, count });
        }
        _ => Descriptor::of(kind).ok_or(Unread::Refused)?,
    };
    let [reg, space] = window.words(at)?;
    let flags = if version.flagged() { window.word(at.wrapping_add(8))? } else { DESCRIPTOR_UNFLAGGED };
    Ok(Body::Descriptor { kind, reg, space, flags })
}

/// 番地 `at` の表の範囲の並び。
///
/// # 契約
/// - 拒む: 範囲の並びが部分に収まらなければ [`Unread::Refused`]
/// - 後: 範囲。0 個なら範囲の番地を見ない @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (確かめるだけ)
#[flux_rs::spec(fn(&Window, Version, u32) -> Result<Vec<Range>, Unread>)]
fn ranges_of(window: &Window<'_>, version: Version, at: u32) -> Result<Vec<Range>, Unread> {
    let [count, first] = window.words(at)?;
    let mut ranges = Vec::new();
    if count == 0 {
        return Ok(ranges);
    }
    for row in window.rows(first, count, version.range_len()).ok_or(Unread::Refused)? {
        let [kind, count, base, space, fifth] = window.words(row)?;
        let (flags, offset) = if version.flagged() { (fifth, window.word(row.wrapping_add(20))?) } else { (Range::unflagged(kind), fifth) };
        ranges.push(Range { kind, count, base, space, flags, offset });
    }
    Ok(ranges)
}

/// 入れ物 `whole` の頭を確かめる。
///
/// # 契約
/// - 拒む: 名前・版 (1.0)・大きさの欄・計算値が違うなら `None`
/// - 後: 部分の数。全てのバイトが同じ 0・1・2 の計算値は確かめない @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// 篩型で絞らない: 塊はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&Window) -> Option<u32>)]
fn headed(whole: &Window<'_>) -> Option<u32> {
    let [magic, _, _, _, _, one, size, count] = whole.words(0).ok()?;
    if magic.to_le_bytes() != *b"DXBC" || one != 1 || size != whole.size {
        return None;
    }
    let (first, rest) = whole.container.get(4..20)?.split_first()?;
    let unchecked = *first <= UNCHECKED && rest.iter().all(|byte| byte == first);
    if unchecked || intact(whole.container) { Some(count) } else { None }
}

/// 入れ物 `container` の初めの RTS0 の部分。
///
/// # 契約
/// - 拒む: [`headed`] が拒む、部分が番地の並びのすぐ後から隙間なく並ばない、入れ物の終わりを 1 バイトより多く越える、RTS0 が無いなら `None`
/// - 後: 部分の番地と大きさ @test(sake::guests d3d12back::the_default_host_matches_windows)
///
/// 篩型で絞らない: 塊はどの値でも (拒むのが仕事)
#[flux_rs::spec(fn(&[u8], u32) -> Option<Window>)]
fn part(container: &[u8], data: u32) -> Option<Window<'_>> {
    let total = u32::try_from(container.len()).ok()?;
    let whole = Window { container, base: 0, place: data, size: total };
    let count = headed(&whole)?;
    let mut end = count.checked_mul(4)?.checked_add(32)?;
    if end > total {
        return None;
    }
    let mut found = Vec::new();
    for at in whole.rows(32, count, 4)? {
        if whole.word(at).ok()? != end {
            return None;
        }
        let base = end.checked_add(8)?;
        if base > total {
            return None;
        }
        let [tag, size] = whole.words(end).ok()?;
        end = base.checked_add(size)?;
        if end > total.saturating_add(1) {
            return None;
        }
        if tag.to_le_bytes() == TAG {
            found.push((base, size));
        }
    }
    let (base, size) = *found.first()?;
    Some(Window { container, base, place: data.wrapping_add(base), size })
}
