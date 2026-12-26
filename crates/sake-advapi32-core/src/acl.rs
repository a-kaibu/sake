//! アクセス制御の一覧 (ACL) のバイトの確かめ・歩き・組み立て (advapi32 の InitializeAcl・IsValidAcl・AddAce・GetAce など)。
//!
//! 一覧は頭の 8 バイト (版・空き・大きさ・項目の数・空き) と、大きさを持つ項目の並び。ゲストのメモリの読み書きは `sake-advapi32` が行う。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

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
/// - 拒む: なし
/// - 後: 許可・拒み・監査・警報と、その条件付き (物の種類の無いもの) は 8 バイト目。物の種類のあるものは版 4 だけで、旗の下の 2 ビットごとに 16 バイト後ろ。組は版 3 から @kani(acl_shapes) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類・版・旗はゲストの値で、どの値もとる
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (範囲の外は断る)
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
///
/// 篩型で絞らない: 切れ端はどの長さでも (範囲の外は断る)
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
///
/// 篩型で絞らない: 項目はどの長さでも (範囲の外は空)
fn after_sid(ace: &[u8]) -> &[u8] {
    let Some(len) = sid_in(ace, PLAIN) else { return &[] };
    ace.get(PLAIN.saturating_add(len)..).absent_default(Absent::PastEnd)
}

/// 属性 `bytes` の頭の、名前の場所が属性の中か。
///
/// # 契約
/// - 後: 先頭の 32 ビットの場所が頭の 16 バイト (場所・種類・旗・値の数) より後で、`bytes` の中なら真 @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 属性はどの長さでも (短ければ偽)
fn names_attribute(bytes: &[u8]) -> bool {
    let Some(name) = bytes.first_chunk::<4>().copied().map(u32::from_le_bytes) else { return false };
    usize::try_from(name).is_ok_and(|name| name >= 16 && name < bytes.len())
}

/// 版 `revision` の一覧の中の、頭の大きさのとおりの項目 `ace` が正しいか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 種類の置き方 ([`shape`]) のとおりに正しい SID が収まり、大きさが 4 の倍数なら正しい。知らない種類は 4 バイト以上なら中も倍数も見ない。SID の後に条件か属性のある種類は、その頭の形でなければ正しくなく、頭の形なら `Unmeasured` @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 項目はゲストのメモリのもので、どの長さでも (範囲の外は断る)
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
///
/// 篩型で絞らない: 一覧はゲストのメモリのもので、どの長さでも (範囲の外は断る)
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
///
/// 篩型で絞らない: 一覧はゲストのメモリのもので、どの長さでも (範囲の外は断る)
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
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[must_use]
    pub const fn at(self, offset: u32) -> u32 {
        self.0.wrapping_add(offset)
    }
}

/// 一覧のバイト `acl` (頭の大きさの分) が正しいか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 版が 2〜4 で頭が収まり、全ての項目が続けて収まって正しければ正しい。頭の空きと項目の後は見ない @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 一覧はゲストのメモリのもので、どの長さでも (範囲の外は断る)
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

/// AddAce に渡した項目の並びを一つ進んだ先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Step {
    /// 次の項目の位置。
    Next(u32),
    /// ちょうど並びの終わり。
    End,
    /// 並びをはみ出す。
    Cut,
    /// 大きさ 0 の項目 (Windows は進まずに戻らない)。
    Endless,
}

/// 長さ `len` の並びの位置 `at` から、大きさ `size` の項目を一つ進む。
///
/// # 契約
/// - 後: 大きさ 0 なら `Endless`、並びの中なら次の位置、ちょうど終われば `End`、超えれば `Cut` @kani(acl_walks) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 位置と長さはどの値でも (32 ビットを超える先は `Cut`)
fn step(at: u32, size: u16, len: u32) -> Step {
    if size == 0 {
        return Step::Endless;
    }
    match at.checked_add(u32::from(size)) {
        Some(next) if next < len => Step::Next(next),
        Some(next) if next == len => Step::End,
        Some(_) | None => Step::Cut,
    }
}

/// 種類 `kind` の項目を、AddAce に渡した版 `revision` で置けるか (一覧の今の版は見ない)。
///
/// # 契約
/// - 後: 組 (4) は版 3 から、物の種類のある 5〜8 は版 4 から。他はどの版でも @kani(acl_shapes) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類と版はゲストの値で、どの値もとる
const fn placeable(kind: u8, revision: u8) -> bool {
    match kind {
        4 => revision > OLDEST,
        5..=8 => revision >= NEWEST,
        _ => true,
    }
}

/// 頼まれた大きさ `size` の一覧の頭に書く大きさ。
///
/// # 契約
/// - 拒む: 0xFFFC を超えれば `None`
/// - 後: 4 の倍数に切り下げた大きさ @kani(acl_shapes) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
fn stored_size(size: u32) -> Option<u16> {
    if size > 0xFFFC {
        return None;
    }
    u16::try_from(size & 0xFFFC).ok()
}

/// 部分が `parts` 個の SID の許可か拒みの項目の大きさ。
///
/// # 契約
/// - 後: 頭とマスクの 8 バイトと SID の長さ @kani(acl_shapes)
#[flux_rs::spec(fn(u8) -> u16{v: v >= 16})]
fn ace_size(parts: u8) -> u16 {
    u16::from(parts).saturating_mul(4).saturating_add(16)
}

/// 一覧 `acl` の番号 `index` の項目の前に、`added` 個の項目の並び `list` を入れたバイト (最後の項目まで)。
///
/// # 契約
/// - 拒む: 一覧の大きさに入らなければ `None`
/// - 後: 前の項目・`list`・残りの項目の並びで、頭の数は `added` 増え、版は今の版と `revision` の大きい方 @kani(acl_inserts) @test(sake::guests acls::the_default_host_matches_windows)
///
/// 篩型で絞らない: 一覧と並びはゲストのメモリのもので、どの長さでも (範囲の外は断る)
fn inserted(acl: &[u8], index: usize, list: &[u8], added: u16, revision: u8) -> Option<Vec<u8>> {
    let count = u16::try_from(word(acl, 4)?).ok()?;
    let at = ace_at(acl, index)?;
    let end = ace_at(acl, usize::from(count))?;
    if end.checked_add(list.len())? > acl.len() {
        return None;
    }
    let mut bytes = Vec::with_capacity(acl.len());
    bytes.extend_from_slice(acl.get(..at)?);
    bytes.extend_from_slice(list);
    bytes.extend_from_slice(acl.get(at..end)?);
    let first = bytes.first_mut()?;
    *first = revision.max(*first);
    bytes.get_mut(4..6)?.copy_from_slice(&count.checked_add(added)?.to_le_bytes());
    Some(bytes)
}

/// 項目の数 `count`・使ったバイト `used`・全体 `size` から作る ACL_SIZE_INFORMATION。
///
/// # 契約
/// - 拒む: 使ったバイトが全体を超えるか、32 ビットに入らなければ `None`
/// - 後: 数・使ったバイト・空きのバイトの並び @test(sake::guests acls::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (合わない組は断る)
fn usage(count: usize, used: usize, size: usize) -> Option<Vec<u8>> {
    let mut told = Vec::with_capacity(12);
    for value in [count, used, size.checked_sub(used)?] {
        told.extend_from_slice(&len32(value)?.to_le_bytes());
    }
    Some(told)
}

/// ACCESS_ALLOWED_ACE_TYPE。
pub const ALLOWED: u8 = 0;
/// ACCESS_DENIED_ACE_TYPE。
pub const DENIED: u8 = 1;
/// 許可の項目の旗に使えるビット (継承の旗と CRITICAL_ACE_FLAG)。
const ALLOWED_FLAGS: u32 = 0x3F;
/// 拒みの項目の旗に使えるビット (継承の旗)。
const DENIED_FLAGS: u32 = 0x1F;

/// 項目の種類で使える旗だけを持つ、旗の 1 バイト。
#[derive(Clone, Copy, Debug)]
pub struct FlagByte(u8);

/// 足す許可か拒みの項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plain {
    /// 種類 ([`ALLOWED`]・[`DENIED`])。
    pub kind: u8,
    /// 旗。
    pub flags: u32,
    /// 許すか拒む権利。
    pub mask: u32,
}

impl Plain {
    /// 旗の 1 バイト。種類の知らない旗があれば `None`。
    #[must_use]
    pub fn flag_byte(&self) -> Option<FlagByte> {
        let known = if self.kind == DENIED { DENIED_FLAGS } else { ALLOWED_FLAGS };
        u8::try_from(self.flags).ok().filter(|_| self.flags & !known == 0).map(FlagByte)
    }

    /// 旗のバイト `flags` と SID `sid` の項目のバイト。SID が部分の数を持たなければ `None`。
    #[must_use]
    pub fn ace(&self, FlagByte(flags): FlagByte, sid: &[u8]) -> Option<Vec<u8>> {
        let [low, high] = ace_size(*sid.get(1)?).to_le_bytes();
        let mut ace = vec![self.kind, flags, low, high];
        ace.extend_from_slice(&self.mask.to_le_bytes());
        ace.extend_from_slice(sid);
        Some(ace)
    }
}

/// 一覧に入れる項目の並び。
#[derive(Clone, Copy, Debug)]
pub struct Insertion<'a> {
    /// この番号の項目の前に入れる (項目の数より大きければ末尾)。
    pub index: usize,
    /// 項目の並びのバイト。
    pub list: &'a [u8],
    /// 並びの項目の数。
    pub added: u16,
    /// 渡した版。
    pub revision: u8,
}

/// 一覧 `acl` に `insertion` を入れたバイト (最後の項目まで)。一覧の大きさに入らないか、歩けない一覧なら `None`。
#[must_use]
pub fn insert(acl: &[u8], insertion: Insertion<'_>) -> Option<Vec<u8>> {
    let index = insertion.index.min(count(acl)?);
    inserted(acl, index, insertion.list, insertion.added, insertion.revision)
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

/// InitializeAcl の引数。
#[derive(Clone, Copy, Debug)]
pub struct Wanted {
    /// 一覧の大きさ。
    pub size: u32,
    /// 版。
    pub revision: u32,
}

/// 一覧を作れない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 大きさが頭より小さい。
    TooSmall,
    /// 大きさか版が範囲の外。
    OutOfRange,
}

impl Wanted {
    /// 項目の無い一覧の頭。大きさは 4 の倍数に切り下げる。
    pub fn head(self) -> Result<[u8; HEAD], Refusal> {
        if self.size < 8 {
            return Err(Refusal::TooSmall);
        }
        let Some([low, high]) = stored_size(self.size).map(u16::to_le_bytes) else { return Err(Refusal::OutOfRange) };
        match u8::try_from(self.revision) {
            Ok(revision) if (OLDEST..=NEWEST).contains(&revision) => Ok([revision, 0, low, high, 0, 0, 0, 0]),
            Ok(_) | Err(std::num::TryFromIntError { .. }) => Err(Refusal::OutOfRange),
        }
    }
}

/// AddAce に渡した項目の並びを、項目の頭を一つずつ受けて数える。
#[derive(Clone, Copy, Debug)]
pub struct Listing {
    /// 次の項目の位置。
    at: u32,
    /// ここまでの項目の数 (65535 で止まる)。
    items: u16,
    /// 並びの長さ。
    len: u32,
    /// 渡した版。
    revision: u8,
}

/// 項目の頭を受けた結果。
#[derive(Clone, Copy, Debug)]
pub enum Listed {
    /// 次の項目の頭を読む。
    More(Listing),
    /// ちょうど終わった (項目の数)。
    Items(u16),
    /// 途中で終わるか、渡した版で置けない種類がある。
    Refused,
    /// 大きさ 0 の項目 (Windows は戻らない)。
    Endless,
}

impl Listing {
    /// 長さ `len` の並びを版 `revision` で数え始める。長さ 0 の並びは項目が無い。
    #[must_use]
    pub const fn start(len: u32, revision: u8) -> Listed {
        if len == 0 { Listed::Items(0) } else { Listed::More(Self { at: 0, items: 1, len, revision }) }
    }

    /// 次に読む項目の頭の、並びの中の位置。
    #[must_use]
    pub const fn at(&self) -> u32 {
        self.at
    }

    /// 項目の頭 (種類・旗・大きさの 4 バイトを little endian の数にしたもの) を受ける。
    #[must_use]
    pub fn take(self, head: u32) -> Listed {
        let [kind, _, low, high] = head.to_le_bytes();
        if !placeable(kind, self.revision) {
            return Listed::Refused;
        }
        match step(self.at, u16::from_le_bytes([low, high]), self.len) {
            Step::Next(next) => Listed::More(Self { at: next, items: self.items.saturating_add(1), ..self }),
            Step::End => Listed::Items(self.items),
            Step::Cut => Listed::Refused,
            Step::Endless => Listed::Endless,
        }
    }
}
