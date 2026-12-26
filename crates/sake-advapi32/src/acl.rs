//! アクセス制御の一覧 (advapi32 の `InitializeAcl`・`IsValidAcl`・`AddAccessAllowedAce`・`AddAce`・`GetAce`・`GetAclInformation` など)。
//!
//! 一覧は 8 バイトの頭 (版・0・大きさ・項目の数・0) と、4 バイトの頭 (種類・旗・大きさ) で始まる項目の並び。呼び出し元のメモリだけを
//! 触る。確かめる順と、種類ごとの SID の場所は Windows 実機 (guest/acls.golden・guest/aclforms.golden) のとおり。

use sake::win::ctx::Capacity;
use sake::win::args::{AccessMask, Flags, Index, InfoClass, Revision};
use sake::end::End;
use sake::guest::{Va, len32};
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use crate::Advapi32;
use crate::sid::memory::read_valid;
use sake_advapi32_core::acl::{ALLOWED, DENIED, HEAD, Insertion, Listed, Listing, Plain, Refusal, Verdict, Wanted, ace_offset, information, insert, revision as known_revision, verdict};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::state;
use crate::cases::Advapi32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// アクセス制御の一覧の関数。
pub static APIS: [Api; 9] = [
    api!(Advapi32, "AddAccessAllowedAce", add_access_allowed_ace),
    api!(Advapi32, "AddAccessAllowedAceEx", add_access_allowed_ace_ex),
    api!(Advapi32, "AddAccessDeniedAce", add_access_denied_ace),
    api!(Advapi32, "AddAccessDeniedAceEx", add_access_denied_ace_ex),
    api!(Advapi32, "AddAce", add_ace),
    api!(Advapi32, "GetAce", get_ace),
    api!(Advapi32, "GetAclInformation", get_acl_information),
    api!(Advapi32, "InitializeAcl", initialize_acl),
    api!(Advapi32, "IsValidAcl", is_valid_acl),
];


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
    let mut state = Listing::start(len, revision);
    loop {
        state = match state {
            Listed::More(listing) => match ctx.read_or_raise::<u32>(Va::new(list.get().wrapping_add(listing.at())))? {
                Ok(head) => listing.take(head),
                Err(reply) => return Ok(Err(reply)),
            },
            Listed::Items(items) => return Ok(Ok(Some(items))),
            Listed::Refused => return Ok(Ok(None)),
            Listed::Endless => return Err(unsupported("AddAce", Advapi32Case::ZeroSizedAce)),
        };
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
pub(crate) fn read_acl(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Va) -> Result<Option<Vec<u8>>, End> {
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
    ctx.read_vec_or_raise(acl, size.max(HEAD))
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

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 大きさが 8 より小さければ ERROR_INSUFFICIENT_BUFFER、版が 2〜4 でないか大きさが 0xFFFC を超えれば ERROR_INVALID_PARAMETER で FALSE。他は版・4 の倍数に切り下げた大きさ・項目 0 の頭だけを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows) @test(sake::guests aclforms::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭を書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Capacity, Revision)) -> Result<Reply, End>)]
fn initialize_acl(ctx: &mut Ctx<'_, '_, Advapi32>, (acl, size, revision): (Va, Capacity, Revision)) -> Result<Reply, End> {
    let head = match (Wanted { size: size.0, revision: revision.0 }).head() {
        Ok(head) => head,
        Err(Refusal::TooSmall) => return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
        Err(Refusal::OutOfRange) => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    let [_, _, low, high, ..] = head;
    // 大きさから書く。
    for (at, bytes) in [(acl.wrapping_add(2), &[low, high][..]), (acl, &head[..])] {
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
    // 今の版と渡した版の大きい方が 4 を超えれば断る。
    let newest = 4;
    let Some(revision) = u8::try_from(revision).ok().filter(|revision| now.max(*revision) <= newest) else { return ctx.fail(WinError::REVISION_MISMATCH, FALSE) };
    let Some(flags) = plain.flag_byte() else { return ctx.fail(WinError::INVALID_FLAGS, FALSE) };
    let Some(bytes) = valid_acl(ctx, api, acl)? else { return ctx.fail(WinError::INVALID_ACL, FALSE) };
    let Some(ace) = plain.ace(flags, &sid) else { return Err(state("読んだ SID の部分の数")) };
    let Some(grown) = insert(&bytes, Insertion { index: usize::MAX, list: &ace, added: 1, revision }) else { return ctx.fail(WinError::ALLOTTED_SPACE_EXCEEDED, FALSE) };
    if let Err(reply) = ctx.write_or_raise(acl, &grown)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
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
    add_plain(ctx, "AddAccessAllowedAce", acl, revision.0, sid, Plain { kind: ALLOWED, flags: 0, mask: mask.0 })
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
    add_plain(ctx, "AddAccessAllowedAceEx", acl, revision.0, sid, Plain { kind: ALLOWED, flags: flags.0, mask: mask.0 })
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
    add_plain(ctx, "AddAccessDeniedAce", acl, revision.0, sid, Plain { kind: DENIED, flags: 0, mask: mask.0 })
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
    add_plain(ctx, "AddAccessDeniedAceEx", acl, revision.0, sid, Plain { kind: DENIED, flags: flags.0, mask: mask.0 })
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
    let list = match ctx.read_vec_or_raise(list, size)? {
        Ok(list) => list,
        Err(reply) => return Ok(reply),
    };
    // usize に入らない番号は、末尾より後ろ。
    let index = match usize::try_from(index.0) {
        Ok(index) => index,
        Err(std::num::TryFromIntError { .. }) => usize::MAX,
    };
    let Some(grown) = insert(&bytes, Insertion { index, list: &list, added, revision }) else { return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE) };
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
    let place = usize::try_from(index.0).ok().and_then(|index| ace_offset(&bytes, index)).and_then(len32);
    let Some(place) = place else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if let Err(reply) = ctx.write_or_raise(out, &acl.get().wrapping_add(place).to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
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
    if known_revision(&bytes).is_none() {
        return ctx.fail(WinError::INVALID_PARAMETER, FALSE);
    }
    let Some(told) = information(&bytes, kind.0) else { return ctx.fail(WinError::INVALID_PARAMETER, FALSE) };
    if usize::try_from(size.0).is_ok_and(|size| size < told.len()) {
        return ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE);
    }
    if let Err(reply) = ctx.write_or_raise(out, &told)? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}
