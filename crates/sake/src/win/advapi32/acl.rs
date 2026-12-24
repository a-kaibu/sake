//! アクセス制御の一覧 (advapi32 の `InitializeAcl`・`IsValidAcl`・`AddAccessAllowedAce`・`AddAce`・`GetAce`・`GetAclInformation` など)。
//!
//! 一覧は 8 バイトの頭 (版・0・大きさ・項目の数・0) と、4 バイトの頭 (種類・旗・大きさ) で始まる項目の並び。呼び出し元のメモリだけを
//! 触る。確かめる順と、種類ごとの SID の場所は Windows 実機 (guest/acls.golden・guest/aclforms.golden) のとおり。

#[cfg(kani)]
mod proofs;

use crate::win::ctx::Capacity;
use crate::win::args::{AccessMask, Flags, Index, InfoClass, Revision};
use crate::end::End;
use crate::guest::{Va, len32};
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::advapi32::sid::memory::{read_valid, valid};
use crate::win::advapi32::sid::sid_len;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::Advapi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// アクセス制御の一覧の関数。
pub static APIS: [Api; 9] = [
    api!(Advapi32, "AddAccessAllowedAce", typed add_access_allowed_ace),
    api!(Advapi32, "AddAccessAllowedAceEx", typed add_access_allowed_ace_ex),
    api!(Advapi32, "AddAccessDeniedAce", typed add_access_denied_ace),
    api!(Advapi32, "AddAccessDeniedAceEx", typed add_access_denied_ace_ex),
    api!(Advapi32, "AddAce", typed add_ace),
    api!(Advapi32, "GetAce", typed get_ace),
    api!(Advapi32, "GetAclInformation", typed get_acl_information),
    api!(Advapi32, "InitializeAcl", typed initialize_acl),
    api!(Advapi32, "IsValidAcl", typed is_valid_acl),
];

/// 一覧の頭の大きさ。
const HEAD: usize = 8;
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
/// ACCESS_ALLOWED_ACE_TYPE。
const ALLOWED: u8 = 0;
/// ACCESS_DENIED_ACE_TYPE。
const DENIED: u8 = 1;
/// 許可の項目の旗に使えるビット (継承の旗と CRITICAL_ACE_FLAG)。
const ALLOWED_FLAGS: u32 = 0x3F;
/// 拒みの項目の旗に使えるビット (継承の旗)。
const DENIED_FLAGS: u32 = 0x1F;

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
enum Verdict {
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
#[flux_rs::spec(fn(u8, u8, u32) -> Shape)]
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
#[flux_rs::spec(fn(&[u8], usize) -> Option<usize>)]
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
#[flux_rs::spec(fn(&[u8], usize) -> Option<usize>)]
fn sid_in(ace: &[u8], at: usize) -> Option<usize> {
    let rest = ace.get(at..)?;
    let revision = rest.first()?;
    let count = rest.get(1)?;
    let len = sid_len(*count);
    if valid(*revision, *count) && len <= rest.len() { Some(len) } else { None }
}

/// 項目 `ace` の 8 バイト目の正しい SID の後のバイト (正しくなければ空)。
///
/// # 契約
/// - 後: SID の終わりから項目の終わりまで @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 項目はどの長さでも (範囲の外は空)
#[flux_rs::spec(fn(&[u8]) -> &[u8])]
fn after_sid(ace: &[u8]) -> &[u8] {
    let Some(len) = sid_in(ace, PLAIN) else { return &[] };
    ace.get(PLAIN.saturating_add(len)..).unwrap_or_default()
}

/// 属性 `bytes` の頭の、名前の場所が属性の中か。
///
/// # 契約
/// - 後: 先頭の 32 ビットの場所が頭の 16 バイト (場所・種類・旗・値の数) より後で、`bytes` の中なら真 @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 属性はどの長さでも (短ければ偽)
#[flux_rs::spec(fn(&[u8]) -> bool)]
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
#[flux_rs::spec(fn(u8, &[u8]) -> Verdict)]
fn ace_verdict(revision: u8, ace: &[u8]) -> Verdict {
    if ace.len() < ACE_HEAD {
        return Verdict::Broken;
    }
    let kind = ace.first().copied().unwrap_or_default();
    let flags = ace.get(PLAIN).copied().unwrap_or_default();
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
#[flux_rs::spec(fn(&[u8], usize) -> Option<usize>)]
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

/// 一覧のバイト `acl` (頭の大きさの分) が正しいか。
///
/// # 契約
/// - 拒む: なし
/// - 後: 版が 2〜4 で頭が収まり、全ての項目が続けて収まって正しければ正しい。頭の空きと項目の後は見ない @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 一覧はゲストのメモリのもので、どの長さでも (範囲の外は断る)
#[flux_rs::spec(fn(&[u8]) -> Verdict)]
fn verdict(acl: &[u8]) -> Verdict {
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
#[flux_rs::spec(fn(u32, u16, u32) -> Step)]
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
#[flux_rs::spec(fn(u8, u8) -> bool)]
const fn placeable(kind: u8, revision: u8) -> bool {
    match kind {
        4 => revision > OLDEST,
        5..=8 => revision >= NEWEST,
        _ => true,
    }
}

/// 番地 `list` の `len` バイトの並びの項目の数 (65535 で止まる) と終わり方。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事、大きさ 0 の項目は `Unsupported`、kome の失敗は `End`
/// - 後: 前から項目の頭だけを読んで進み ([`step`])、ちょうど終われば項目の数。途中で終わる並びと、渡した版 `revision` で置けない種類 ([`placeable`]) のある並びは `None`。SID は見ない @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 並びはゲストのメモリのもので、どの長さでも
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, u32, u8) -> Result<Result<Option<u16>, Reply>, End>)]
fn listed(ctx: &mut Ctx<'_, '_, Advapi32>, list: Va, len: u32, revision: u8) -> Result<Result<Option<u16>, Reply>, End> {
    if len == 0 {
        return Ok(Ok(Some(0)));
    }
    let mut at = 0u32;
    let mut count = 1u16;
    loop {
        let (kind, size) = match ctx.read_or_raise::<[u8; 4]>(Va::new(list.get().wrapping_add(at)))? {
            Ok([kind, _, low, high]) => (kind, u16::from_le_bytes([low, high])),
            Err(reply) => return Ok(Err(reply)),
        };
        if !placeable(kind, revision) {
            return Ok(Ok(None));
        }
        match step(at, size, len) {
            Step::Next(next) => at = next,
            Step::End => return Ok(Ok(Some(count))),
            Step::Cut => return Ok(Ok(None)),
            Step::Endless => return Err(unsupported("AddAce", Advapi32Case::ZeroSizedAce)),
        }
        count = count.saturating_add(1);
    }
}

/// 番地 `acl` の一覧のバイト (頭の大きさの分)。
///
/// # 契約
/// - 拒む: 読めないか、頭の大きさが頭より小さければ `None`、kome の失敗は `End`
/// - 後: 頭の大きさのとおりのバイト @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Option<Vec<u8>>, End>)]
fn read_acl(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Va) -> Result<Option<Vec<u8>>, End> {
    let Ok([_, _, low, high, _, _, _, _]) = abi::read_value::<[u8; HEAD]>(ctx.process(), ctx.env(), acl).or_fault()? else { return Ok(None) };
    let size = usize::from(u16::from_le_bytes([low, high]));
    if size < HEAD {
        return Ok(None);
    }
    Ok(abi::read_vec(ctx.process(), ctx.env(), acl, size).or_fault()?.ok())
}

/// 番地 `acl` の一覧のバイト (頭の大きさの分)。[`read_acl`] と違い、触れなければ例外を起こす。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 頭の大きさのとおりのバイト (頭より小さければ頭だけ) @test(sake::guests rawptr::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<Vec<u8>, Reply>, End>)]
fn touch_acl(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Va) -> Result<Result<Vec<u8>, Reply>, End> {
    let size = match ctx.read_or_raise::<[u8; HEAD]>(acl)? {
        Ok([_, _, low, high, _, _, _, _]) => usize::from(u16::from_le_bytes([low, high])),
        Err(reply) => return Ok(Err(reply)),
    };
    let at = ctx.at();
    abi::read_vec(ctx.process(), ctx.env(), acl, size.max(HEAD)).or_raise(at)
}

/// 番地 `acl` の正しい一覧のバイト。
///
/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧は `api` の `Unsupported`、kome の失敗は `End`
/// - 後: [`verdict`] が正しければバイト、正しくなければ (NULL も読めないものも) `None` @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Va) -> Result<Option<Vec<u8>>, End>)]
pub(super) fn valid_acl(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, acl: Va) -> Result<Option<Vec<u8>>, End> {
    let Some(bytes) = read_acl(ctx, acl)? else { return Ok(None) };
    match verdict(&bytes) {
        Verdict::Valid => Ok(Some(bytes)),
        Verdict::Broken => Ok(None),
        Verdict::Unmeasured => Err(unsupported(api, Advapi32Case::AceWithData)),
    }
}

/// 頼まれた大きさ `size` の一覧の頭に書く大きさ。
///
/// # 契約
/// - 拒む: 0xFFFC を超えれば `None`
/// - 後: 4 の倍数に切り下げた大きさ @kani(acl_shapes) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはゲストの値で、u32 の全ての値をとる
#[flux_rs::spec(fn(u32) -> Option<u16>)]
fn stored_size(size: u32) -> Option<u16> {
    if size > 0xFFFC {
        return None;
    }
    u16::try_from(size & 0xFFFC).ok()
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 大きさが 8 より小さければ ERROR_INSUFFICIENT_BUFFER、版が 2〜4 でないか大きさが 0xFFFC を超えれば ERROR_INVALID_PARAMETER で FALSE。他は版・4 の倍数に切り下げた大きさ・項目 0 の頭だけを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Capacity, Revision)) -> Result<Reply, End>)]
fn initialize_acl(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, size, revision): (Va, Capacity, Revision)) -> Result<Reply, End> {
    if size.0 < 8 {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    let Some([low, high]) = stored_size(size.0).map(u16::to_le_bytes) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let Some(revision) = u8::try_from(revision.0).ok().filter(|revision| (OLDEST..=NEWEST).contains(revision)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    // 大きさから書く。
    for (at, bytes) in [(acl.wrapping_add(2), &[low, high][..]), (acl, &[revision, 0, low, high, 0, 0, 0, 0][..])] {
        if let Err(reply) = ctx.write_or_raise(at, bytes)? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧は `Unsupported`
/// - 後: [`valid_acl`] なら TRUE (最後のエラーは変えない)。他は ERROR_INVALID_ACL で FALSE @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn is_valid_acl(ctx: &mut Ctx<'_, '_, Advapi32>, (acl,): (Va,)) -> Result<Reply, End> {
    match valid_acl(ctx, "IsValidAcl", acl)? {
        Some(_) => Ok(Reply::Return(TRUE)),
        None => ctx.fail(WinError::INVALID_ACL, FALSE),
    }
}

/// 足す項目。
#[derive(Clone, Copy, Debug)]
struct Plain {
    /// 種類 ([`ALLOWED`]・[`DENIED`])。
    kind: u8,
    /// 使える旗。
    known_flags: u32,
    /// 旗。
    flags: u32,
    /// 許すか拒む権利。
    mask: u32,
}

/// 一覧 `acl` の最後に、SID `sid` の項目 `plain` を足す。
///
/// # 契約
/// - 拒む: SID の後の中身による項目のある一覧は `api` の `Unsupported`。触れない番地は access violation の返事
/// - 後: 確かめる順に、正しくない SID は ERROR_INVALID_SID、今の版か渡した版が 4 を超えれば ERROR_REVISION_MISMATCH、知らない旗は ERROR_INVALID_FLAGS、正しくない一覧は ERROR_INVALID_ACL、入る所が無ければ ERROR_ALLOTTED_SPACE_EXCEEDED で FALSE。足せば、一覧の版は今の版と渡した版の大きい方になり TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書いた後で頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &str, Va, u32, Va, Plain) -> Result<Reply, End>)]
fn add_plain(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, acl: Va, revision: u32, sid: Va, plain: Plain) -> Result<Reply, End> {
    let Some(sid) = read_valid(ctx, sid)? else { return ctx.fail(WinError::INVALID_SID, FALSE) };
    let now = match ctx.read_or_raise::<[u8; 1]>(acl)? {
        Ok([now]) => now,
        Err(reply) => return Ok(reply),
    };
    let Some(revision) = u8::try_from(revision).ok().filter(|revision| now.max(*revision) <= NEWEST) else { return ctx.fail(WinError::REVISION_MISMATCH, FALSE) };
    let Some(flags) = u8::try_from(plain.flags).ok().filter(|_| plain.flags & !plain.known_flags == 0) else { return ctx.fail(WinError::INVALID_FLAGS, FALSE) };
    let Some(bytes) = valid_acl(ctx, api, acl)? else { return ctx.fail(WinError::INVALID_ACL, FALSE) };
    let [low, high] = ace_size(sid.get(1).copied().unwrap_or_default()).to_le_bytes();
    let mut ace = vec![plain.kind, flags, low, high];
    ace.extend_from_slice(&plain.mask.to_le_bytes());
    ace.extend_from_slice(&sid);
    let count = word(&bytes, 4).unwrap_or_default();
    let Some(grown) = inserted(&bytes, count, &ace, 1, revision) else { return ctx.fail(WinError::ALLOTTED_SPACE_EXCEEDED, FALSE) };
    if let Err(reply) = ctx.write_or_raise(acl, &grown)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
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
#[flux_rs::spec(fn(&[u8], usize, &[u8], u16, u8) -> Option<Vec<u8>>)]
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

/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で許可の項目を旗 0 で足す @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書いた後で頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision, AccessMask, Va)) -> Result<Reply, End>)]
fn add_access_allowed_ace(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, revision, mask, sid): (Va, Revision, AccessMask, Va)) -> Result<Reply, End> {
    add_plain(ctx, "AddAccessAllowedAce", acl, revision.0, sid, Plain { kind: ALLOWED, known_flags: ALLOWED_FLAGS, flags: 0, mask: mask.0 })
}

/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で許可の項目を足す @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書いた後で頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision, Flags, AccessMask, Va)) -> Result<Reply, End>)]
fn add_access_allowed_ace_ex(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, revision, flags, mask, sid): (Va, Revision, Flags, AccessMask, Va)) -> Result<Reply, End> {
    add_plain(ctx, "AddAccessAllowedAceEx", acl, revision.0, sid, Plain { kind: ALLOWED, known_flags: ALLOWED_FLAGS, flags: flags.0, mask: mask.0 })
}

/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で拒みの項目を旗 0 で足す @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書いた後で頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision, AccessMask, Va)) -> Result<Reply, End>)]
fn add_access_denied_ace(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, revision, mask, sid): (Va, Revision, AccessMask, Va)) -> Result<Reply, End> {
    add_plain(ctx, "AddAccessDeniedAce", acl, revision.0, sid, Plain { kind: DENIED, known_flags: DENIED_FLAGS, flags: 0, mask: mask.0 })
}

/// # 契約
/// - 拒む: [`add_plain`] と同じ
/// - 後: [`add_plain`] で拒みの項目を足す @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目を書いた後で頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision, Flags, AccessMask, Va)) -> Result<Reply, End>)]
fn add_access_denied_ace_ex(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, revision, flags, mask, sid): (Va, Revision, Flags, AccessMask, Va)) -> Result<Reply, End> {
    add_plain(ctx, "AddAccessDeniedAceEx", acl, revision.0, sid, Plain { kind: DENIED, known_flags: DENIED_FLAGS, flags: flags.0, mask: mask.0 })
}

/// # 契約
/// - 拒む: 大きさ 0 の項目のある並び、255 を超える版、SID の後の中身による項目のある一覧は `Unsupported`。触れない番地は access violation の返事
/// - 後: 正しくない一覧と、途中で終わる並びと、渡した版に合わない種類 ([`placeable`]) のある並びは ERROR_INVALID_PARAMETER、入る所が無ければ ERROR_INSUFFICIENT_BUFFER で FALSE。他は番号 `index` の項目の前 (項目の数を超えれば最後) に入れ、一覧の版は今の版と渡した版の大きい方になり TRUE (最後のエラーは変えない)。並びの項目の SID は見ない @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 並びを書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision, Index, Va, Capacity)) -> Result<Reply, End>)]
fn add_ace(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, revision, index, list, size): (Va, Revision, Index, Va, Capacity)) -> Result<Reply, End> {
    const API: &str = "AddAce";
    let Some(bytes) = valid_acl(ctx, API, acl)? else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    let revision = u8::try_from(revision.0).map_err(|_| unsupported(API, Advapi32Case::AclRevisionOver255))?;
    let added = match listed(ctx, list, size.0, revision)? {
        Ok(Some(added)) => added,
        Ok(None) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
        Err(reply) => return Ok(reply),
    };
    // 一覧より長い並びは入らないので、読まない。
    let Some(size) = usize::try_from(size.0).ok().filter(|size| *size <= bytes.len()) else { return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE) };
    let at = ctx.at();
    let list = match abi::read_vec(ctx.process(), ctx.env(), list, size).or_raise(at)? {
        Ok(list) => list,
        Err(reply) => return Ok(reply),
    };
    let count = word(&bytes, 4).unwrap_or_default();
    let index = usize::try_from(index.0).map_or(count, |index| index.min(count));
    let Some(grown) = inserted(&bytes, index, &list, added, revision) else { return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE) };
    if let Err(reply) = ctx.write_or_raise(acl, &grown)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 版が 2〜4 でない一覧と、項目の数以上の番号と、一覧からはみ出す項目は ERROR_INVALID_PARAMETER で FALSE (何も書かない)。他は項目の番地を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Index, Va)) -> Result<Reply, End>)]
fn get_ace(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, index, out): (Va, Index, Va)) -> Result<Reply, End> {
    let bytes = match touch_acl(ctx, acl)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let known = bytes.first().is_some_and(|revision| (OLDEST..=NEWEST).contains(revision));
    let index = usize::try_from(index.0).ok().filter(|index| known && word(&bytes, 4).is_some_and(|count| *index < count));
    let Some(place) = index.and_then(|index| ace_at(&bytes, index)).and_then(len32) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if let Err(reply) = ctx.write_or_raise(out, &acl.get().wrapping_add(place).to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// 項目の数 `count`・使ったバイト `used`・全体 `size` から作る ACL_SIZE_INFORMATION。
///
/// # 契約
/// - 拒む: 使ったバイトが全体を超えるか、32 ビットに入らなければ `None`
/// - 後: 数・使ったバイト・空きのバイトの並び @test(sake::guests acls::the_default_host_matches_windows)
///
/// 篩型で絞らない: どの値でも (合わない組は断る)
#[flux_rs::spec(fn(usize, usize, usize) -> Option<Vec<u8>>)]
fn usage(count: usize, used: usize, size: usize) -> Option<Vec<u8>> {
    let mut told = Vec::with_capacity(12);
    for value in [count, used, size.checked_sub(used)?] {
        told.extend_from_slice(&len32(value)?.to_le_bytes());
    }
    Some(told)
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 版が 2〜4 でない一覧と、1・2 でない種類は ERROR_INVALID_PARAMETER、入れ物の大きさが足りなければ ERROR_INSUFFICIENT_BUFFER で FALSE (何も書かない)。種類 1 は版の 4 バイト、種類 2 は項目の数・使ったバイト (項目が一覧をはみ出せば一覧の大きさ)・空きのバイトの 12 バイトを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Capacity, InfoClass)) -> Result<Reply, End>)]
fn get_acl_information(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, out, size, kind): (Va, Va, Capacity, InfoClass)) -> Result<Reply, End> {
    let bytes = match touch_acl(ctx, acl)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let Some(revision) = bytes.first().copied().filter(|revision| (OLDEST..=NEWEST).contains(revision)) else {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    };
    let told = match kind.0 {
        1 => Some(u32::from(revision).to_le_bytes().to_vec()),
        2 => {
            let count = word(&bytes, 4).unwrap_or_default();
            usage(count, ace_at(&bytes, count).unwrap_or(bytes.len()), bytes.len())
        }
        _ => None,
    };
    let Some(told) = told else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if usize::try_from(size.0).is_ok_and(|size| size < told.len()) {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    if let Err(reply) = ctx.write_or_raise(out, &told)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}
