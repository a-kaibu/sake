//! アクセス制御の一覧 (ACL) のバイトの確かめ・歩き・組み立て (advapi32 の InitializeAcl・IsValidAcl・AddAce・GetAce など)。
//!
//! 一覧は頭の 8 バイト (版・空き・大きさ・項目の数・空き) と、大きさを持つ項目の並び。ゲストのメモリの読み書きは [`calls`] と [`memory`] が行う。

pub mod calls;
mod edit;
pub mod memory;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

pub use self::edit::{ALLOWED, DENIED, FlagByte, Insertion, Listed, Listing, Plain, Refusal, Wanted, insert};

use sake_num::{Absent, OrAbsent as _, len32};

use crate::sid::{Head, len as sid_len, valid};

/// 一覧の頭の大きさ。
pub const HEAD: usize = 8;

/// 項目の頭 (種類・旗・大きさ) の大きさ。
const ACE_HEAD: usize = 4;

/// 一覧の版の最も小さいもの (ACL_REVISION)。
const OLDEST: u8 = 2;

/// 一覧の版の最も大きいもの (ACL_REVISION_DS)。
const NEWEST: u8 = 4;

/// 許可と拒みの項目の、頭とマスクの大きさ (SID はこの後)。
const PLAIN: usize = 8;

/// 組の項目 (COMPOUND_ACE) の種類の、COMPOUND_ACE_IMPERSONATION。
const IMPERSONATION: usize = 1;

/// 条件の頭。
const CONDITION: &[u8] = b"artx";

/// 項目の種類ごとの、SID の置き方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// 項目のこのバイトに SID が一つ。
    Sid(usize),
    /// 組になった項目 (ACCESS_ALLOWED_COMPOUND_ACE): 二つの SID が続く。
    Pair,
    /// 部分が一つ以上の SID (SYSTEM_SCOPED_POLICY_ID_ACE)。
    Policy,
    /// SID の後に、名前の場所で始まる属性 (CLAIM_SECURITY_ATTRIBUTE_RELATIVE_V1) が続く (SYSTEM_RESOURCE_ATTRIBUTE_ACE)。
    Attribute,
    /// SID の後に、`artx` で始まる条件が続く (SYSTEM_ACCESS_FILTER_ACE)。
    Filter,
    /// SID を確かめない (知らない種類)。
    Free,
    /// この版の一覧には置けない。
    Refused,
}

/// 確かめた答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// 正しい。
    Valid,
    /// 正しくない。
    Broken,
    /// SID の後の条件か属性の中身による (測っていない)。
    Unmeasured,
}

/// 版 `revision` の一覧の、種類 `kind`・旗 `flags` (物の種類の旗) の項目の SID の置き方。
///
/// # 契約
/// - 後: 許可・拒み・監査・警報と、その条件付き (物の種類の無いもの) は 8 バイト目。物の種類のあるものは版 4 だけで、旗の下の 2 ビットごとに 16 バイト後ろ。組は版 3 から @kani(acl_shapes) @test(sake::guests aclforms::the_default_host_matches_windows)
const fn shape(revision: u8, kind: u8, flags: u32) -> Shape {
    match kind {
        0..=3 | 9 | 10 | 13 | 14 | 0x11 | 0x14 => Shape::Sid(PLAIN),
        5..=8 | 11 | 12 | 15 | 0x10 => {
            if revision < NEWEST {
                return Shape::Refused;
            }
            match flags & 3 {
                0 => Shape::Sid(12),
                1 | 2 => Shape::Sid(28),
                _ => Shape::Sid(44),
            }
        }
        4 if revision > OLDEST => Shape::Pair,
        4 => Shape::Refused,
        0x12 => Shape::Attribute,
        0x13 => Shape::Policy,
        0x15 => Shape::Filter,
        0x16.. => Shape::Free,
    }
}

/// `bytes` の、位置 `at` の 16 ビットの値。
///
/// # 契約
/// - 拒む: 範囲の外なら `None`
/// - 後: 小さい桁からの値 @kani(acl_walks)
fn word(bytes: &[u8], at: usize) -> Option<usize> {
    let low = bytes.get(at)?;
    let high = bytes.get(at.checked_add(1)?)?;
    Some(usize::from(u16::from_le_bytes([*low, *high])))
}

/// 項目 `ace` の位置 `at` の正しい SID の長さ。
///
/// # 契約
/// - 拒む: 正しくないか、項目からはみ出せば `None`
/// - 後: 版と部分の数が正しく、項目の中に収まるなら長さ @kani(acl_walks) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
fn sid_in(ace: &[u8], at: usize) -> Option<usize> {
    let rest = ace.get(at..)?;
    let revision = rest.first()?;
    let count = rest.get(1)?;
    let len = sid_len(*count);
    if valid(Head { revision: *revision, count: *count }) && len <= rest.len() { Some(len) } else { None }
}

/// 項目 `ace` の 8 バイト目の正しい SID の後のバイト (正しくなければ空)。
///
/// # 契約
/// - 後: SID の終わりから項目の終わりまで @test(sake::guests aclforms::the_default_host_matches_windows)
fn after_sid(ace: &[u8]) -> &[u8] {
    let Some(len) = sid_in(ace, PLAIN) else { return &[] };
    ace.get(PLAIN.saturating_add(len)..).absent_default(Absent::PastEnd)
}

/// 属性 `bytes` の頭の、名前の場所が属性の中か。
///
/// # 契約
/// - 後: 先頭の 32 ビットの場所が頭の 16 バイト (場所・種類・旗・値の数) より後で、`bytes` の中なら真 @test(sake::guests aclforms::the_default_host_matches_windows)
fn names_attribute(bytes: &[u8]) -> bool {
    let Some(name) = bytes.first_chunk::<4>().copied().map(u32::from_le_bytes) else { return false };
    usize::try_from(name).is_ok_and(|name| name >= 16 && name < bytes.len())
}

/// 版 `revision` の一覧の中の、頭の大きさのとおりの項目 `ace` が正しいか。
///
/// # 契約
/// - 後: 種類の置き方 ([`shape`]) のとおりに正しい SID が収まり、大きさが 4 の倍数なら正しい。知らない種類は 4 バイト以上なら中も倍数も見ない。SID の後に条件か属性のある種類は、その頭の形でなければ正しくなく、頭の形なら `Unmeasured` @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
fn ace_verdict(revision: u8, ace: &[u8]) -> Verdict {
    let Some(&[kind, _, _, _]) = ace.first_chunk::<ACE_HEAD>() else { return Verdict::Broken };
    let flags = ace.get(PLAIN).copied().absent(Absent::PastEnd, 0);
    let shape = shape(revision, kind, u32::from(flags));
    if shape != Shape::Free && !ace.len().is_multiple_of(4) {
        return Verdict::Broken;
    }
    let holds = match shape {
        Shape::Free => true,
        Shape::Refused => false,
        Shape::Sid(at) => sid_in(ace, at).is_some(),
        Shape::Policy => sid_in(ace, PLAIN).is_some_and(|len| len > sid_len(0)),
        Shape::Pair => word(ace, PLAIN) == Some(IMPERSONATION) && sid_in(ace, 12).is_some_and(|len| sid_in(ace, len.saturating_add(12)).is_some()),
        Shape::Attribute => {
            if names_attribute(after_sid(ace)) {
                return Verdict::Unmeasured;
            }
            false
        }
        Shape::Filter => {
            if after_sid(ace).starts_with(CONDITION) {
                return Verdict::Unmeasured;
            }
            false
        }
    };
    if holds { Verdict::Valid } else { Verdict::Broken }
}

/// 一覧のバイト `acl` の、番号 `index` の項目の先頭 (`index` が項目の数なら、最後の項目の次)。
///
/// # 契約
/// - 拒む: 途中の項目が一覧からはみ出せば `None`
/// - 後: 項目の大きさを足して進んだ場所 (頭より小さい大きさも断らない) で、頭より前でなく `acl` の長さを超えない @kani(acl_walks) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
fn ace_at(acl: &[u8], index: usize) -> Option<usize> {
    let mut at = HEAD;
    let mut left = index;
    while left > 0 {
        let size = word(acl, at.checked_add(2)?)?;
        at = at.checked_add(size)?;
        if at > acl.len() {
            return None;
        }
        left = left.saturating_sub(1);
    }
    Some(at)
}

/// 一覧のバイト `acl` の項目を順に (頭の大きさのとおり)。
///
/// # 契約
/// - 拒む: 項目の数が読めないか、途中の項目が一覧からはみ出せば `None`
/// - 後: 頭の数の項目の並びで、順に並びは一覧の中で続く @kani(acl_walks) @test(sake::guests accesscheck::the_default_host_matches_windows)
#[must_use]
pub fn entries(acl: &[u8]) -> Option<Vec<&[u8]>> {
    (0..count(acl)?).map(|index| acl.get(ace_at(acl, index)?..ace_at(acl, index.checked_add(1)?)?)).collect()
}

/// ゲストのメモリの一覧の番地。位置や大きさと取り違えないための型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Base(pub u32);

impl Base {
    /// 一覧の先頭から `offset` バイト先の番地。
    ///
    /// # 契約
    /// - 後: 番地と距離の和 (32 ビットで回す) @kani(acl_walks)
    #[must_use]
    pub const fn at(self, offset: u32) -> u32 {
        self.0.wrapping_add(offset)
    }
}

/// 一覧のバイト `acl` (頭の大きさの分) が正しいか。
///
/// # 契約
/// - 後: 版が 2〜4 で頭が収まり、全ての項目が続けて収まって正しければ正しい。頭の空きと項目の後は見ない @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
#[must_use]
pub fn verdict(acl: &[u8]) -> Verdict {
    let Some(revision) = acl.first().copied() else { return Verdict::Broken };
    let Some(count) = word(acl, 4) else { return Verdict::Broken };
    if !(OLDEST..=NEWEST).contains(&revision) || acl.len() < HEAD {
        return Verdict::Broken;
    }
    let mut at = HEAD;
    for _ in 0..count {
        let size = at.checked_add(2).and_then(|place| word(acl, place));
        let Some(end) = size.and_then(|size| at.checked_add(size)) else { return Verdict::Broken };
        let Some(ace) = acl.get(at..end) else { return Verdict::Broken };
        match ace_verdict(revision, ace) {
            Verdict::Valid => at = end,
            other @ (Verdict::Broken | Verdict::Unmeasured) => return other,
        }
    }
    Verdict::Valid
}

/// 項目の数 `count`・使ったバイト `used`・全体 `size` から作る ACL_SIZE_INFORMATION。
///
/// # 契約
/// - 拒む: 使ったバイトが全体を超えるか、32 ビットに入らなければ `None`
/// - 後: 数・使ったバイト・空きのバイトの並び @test(sake::guests acls::the_default_host_matches_windows)
fn usage(count: usize, used: usize, size: usize) -> Option<Vec<u8>> {
    let mut told = Vec::with_capacity(12);
    for value in [count, used, size.checked_sub(used)?] {
        told.extend_from_slice(&len32(value)?.to_le_bytes());
    }
    Some(told)
}

/// 一覧の頭の言う項目の数。
#[must_use]
fn count(acl: &[u8]) -> Option<usize> {
    word(acl, 4)
}

/// 版が 2〜4 の一覧なら、その版。
#[must_use]
pub fn revision(acl: &[u8]) -> Option<u8> {
    acl.first().copied().filter(|revision| (OLDEST..=NEWEST).contains(revision))
}

/// 一覧の番号 `index` の項目の位置 (GetAce)。版が 2〜4 でないか、番号が項目の数以上か、途中の項目がはみ出せば `None`。
#[must_use]
pub fn ace_offset(acl: &[u8], index: usize) -> Option<usize> {
    revision(acl)?;
    if index >= count(acl)? {
        return None;
    }
    ace_at(acl, index)
}

/// GetAclInformation の種類 `class` の答え: 1 は版の 4 バイト、2 は項目の数・使ったバイト (項目が一覧をはみ出せば一覧の大きさ)・
/// 空きのバイト。版が 2〜4 でないか他の種類なら `None`。
#[must_use]
pub fn information(acl: &[u8], class: u32) -> Option<Vec<u8>> {
    let revision = revision(acl)?;
    match class {
        1 => Some(u32::from(revision).to_le_bytes().to_vec()),
        2 => {
            let items = count(acl)?;
            usage(items, ace_at(acl, items).absent(Absent::Windows("aclforms"), acl.len()), acl.len())
        }
        _ => None,
    }
}
