//! 一覧を作る側 (InitializeAcl・AddAce・AddAccessAllowedAce など): 大きさと版の確かめと、項目の組み立てと差し込み。

use super::{HEAD, NEWEST, OLDEST, ace_at, count, word};

/// AddAce に渡した項目の並びを一つ進んだ先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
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
pub(super) fn step(at: u32, size: u16, len: u32) -> Step {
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
pub(super) const fn placeable(kind: u8, revision: u8) -> bool {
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
pub(super) fn stored_size(size: u32) -> Option<u16> {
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
pub(super) fn ace_size(parts: u8) -> u16 {
    u16::from(parts).saturating_mul(4).saturating_add(16)
}

/// 一覧 `acl` の番号 `index` の項目の前に、`added` 個の項目の並び `list` を入れたバイト (最後の項目まで)。
///
/// # 契約
/// - 拒む: 一覧の大きさに入らなければ `None`
/// - 後: 前の項目・`list`・残りの項目の並びで、頭の数は `added` 増え、版は今の版と `revision` の大きい方 @kani(acl_inserts) @test(sake::guests acls::the_default_host_matches_windows)
pub(super) fn inserted(acl: &[u8], index: usize, list: &[u8], added: u16, revision: u8) -> Option<Vec<u8>> {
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
