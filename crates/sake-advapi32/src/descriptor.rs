//! セキュリティ記述子 (advapi32 の `InitializeSecurityDescriptor`・`SetSecurityDescriptorDacl`・`GetSecurityDescriptorOwner` など)。
//!
//! 記述子は 20 バイトの頭 (版・0・制御の旗・所有者・組・システムの一覧・許可の一覧) で、欄は番地か、自分に続く形 (SE_SELF_RELATIVE)
//! なら記述子の先頭からの距離。答えは Windows 実機 (guest/acls.golden) のとおり。

use sake::win::args::{Bool32, Revision};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use crate::Advapi32;
use sake_advapi32_core::descriptor::{At, Head, Length, List, Principal, REVISION};
use crate::acl::valid_acl;
use crate::sid::memory::{part_count, read_valid};
use sake_advapi32_core::sid::size;
use sake::win::api::{Api, FALSE, TRUE, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

/// セキュリティ記述子の関数。
pub static APIS: [Api; 11] = [
    api!(Advapi32, "GetSecurityDescriptorControl", get_security_descriptor_control),
    api!(Advapi32, "GetSecurityDescriptorDacl", get_security_descriptor_dacl),
    api!(Advapi32, "GetSecurityDescriptorGroup", get_security_descriptor_group),
    api!(Advapi32, "GetSecurityDescriptorLength", get_security_descriptor_length),
    api!(Advapi32, "GetSecurityDescriptorOwner", get_security_descriptor_owner),
    api!(Advapi32, "InitializeSecurityDescriptor", initialize_security_descriptor),
    api!(Advapi32, "IsValidSecurityDescriptor", is_valid_security_descriptor),
    api!(Advapi32, "SetSecurityDescriptorDacl", set_security_descriptor_dacl),
    api!(Advapi32, "SetSecurityDescriptorGroup", set_security_descriptor_group),
    api!(Advapi32, "SetSecurityDescriptorOwner", set_security_descriptor_owner),
    api!(Advapi32, "SetSecurityDescriptorSacl", set_security_descriptor_sacl),
];

/// 記述子 `at` の頭を読み、版を確かめる。
///
/// # 契約
/// - 拒む: 触れなければ access violation、版が 1 でなければ ERROR_UNKNOWN_REVISION で FALSE の返事。kome の失敗は `End`
/// - 後: 版 1 の頭 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<Head, Reply>, End>)]
fn known_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<Result<Head, Reply>, End> {
    let head = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => Head::read(bytes),
        Err(reply) => return Ok(Err(reply)),
    };
    if head.revision != REVISION {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE).map(Err);
    }
    Ok(Ok(head))
}

/// 記述子 `at` の頭を読み、番地で指す形の書き換えられる記述子かを確かめる。
///
/// # 契約
/// - 拒む: [`known_head`] の返事と、自分に続く形なら ERROR_INVALID_SECURITY_DESCR で FALSE の返事。kome の失敗は `End`
/// - 後: 番地で指す形の頭 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<Head, Reply>, End>)]
fn settable_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<Result<Head, Reply>, End> {
    match known_head(ctx, at)? {
        Ok(head) if head.relative() => ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE).map(Err),
        other => Ok(other),
    }
}

/// 番地と値の組を順に書く。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 全てを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の値を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &[(Va, u32)]) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Advapi32>, values: &[(Va, u32)]) -> Result<Reply, End> {
    for (out, value) in values {
        if let Err(reply) = ctx.write_or_raise(*out, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// 記述子 `at` へ頭 `head` を書く。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 20 バイトを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, Head) -> Result<Reply, End>)]
fn put_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va, head: Head) -> Result<Reply, End> {
    if let Err(reply) = ctx.write_or_raise(at, &head.bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 版が 1 でなければ何も書かずに ERROR_UNKNOWN_REVISION で FALSE。1 なら版の他が全て 0 の 20 バイトを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision)) -> Result<Reply, End>)]
fn initialize_security_descriptor(ctx: &mut Ctx<'_, '_, Advapi32>, (at, revision): (Va, Revision)) -> Result<Reply, End> {
    if revision.0 != u32::from(REVISION) {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE);
    }
    put_head(ctx, at, Head::EMPTY)
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: SID を確かめずに所有者の欄を書き、既定の旗を `defaulted` が 0 でないかにして TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_owner(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, head.with_principal(Principal::Owner, sid.get(), defaulted.0 != 0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`known_head`] の返事と、触れない番地は access violation の返事
/// - 後: 所有者の番地 (無ければ 0) と既定の旗 (0 か 1) を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_owner(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Va)) -> Result<Reply, End> {
    match known_head(ctx, at)? {
        Ok(head) => answer(ctx, &[(sid, head.principal(At(at.get()), Principal::Owner)), (defaulted, u32::from(head.principal_defaulted(Principal::Owner)))]),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: SID を確かめずに組の欄を書き、既定の旗を `defaulted` が 0 でないかにして TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_group(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, head.with_principal(Principal::Group, sid.get(), defaulted.0 != 0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`known_head`] の返事と、触れない番地は access violation の返事
/// - 後: 組の番地 (無ければ 0) と既定の旗 (0 か 1) を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_group(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Va)) -> Result<Reply, End> {
    match known_head(ctx, at)? {
        Ok(head) => answer(ctx, &[(sid, head.principal(At(at.get()), Principal::Group)), (defaulted, u32::from(head.principal_defaulted(Principal::Group)))]),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: 許可の一覧を確かめずに [`Head::with_list`] の頭を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Bool32, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_dacl(ctx: &mut Ctx<'_, '_, Advapi32>, (at, present, acl, defaulted): (Va, Bool32, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, head.with_list(List::Dacl, (present.0 != 0).then_some(acl.get()), defaulted.0 != 0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: システムの一覧を確かめずに [`Head::with_list`] の頭を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Bool32, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_sacl(ctx: &mut Ctx<'_, '_, Advapi32>, (at, present, acl, defaulted): (Va, Bool32, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, head.with_list(List::Sacl, (present.0 != 0).then_some(acl.get()), defaulted.0 != 0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`known_head`] の返事と、触れない番地は access violation の返事
/// - 後: 許可の一覧があれば一覧の番地 (NULL の一覧は 0)・1・既定の旗 (0 か 1) を、無ければ 0 と 0 を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_dacl(ctx: &mut Ctx<'_, '_, Advapi32>, (at, present, acl, defaulted): (Va, Va, Va, Va)) -> Result<Reply, End> {
    match known_head(ctx, at)? {
        Ok(head) => {
            let default = (defaulted, u32::from(head.list_defaulted(List::Dacl)));
            match head.list(At(at.get()), List::Dacl) {
                Some(list) => answer(ctx, &[(acl, list), (present, TRUE), default]),
                None => answer(ctx, &[(present, FALSE), (defaulted, FALSE)]),
            }
        }
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 版を 32 ビットで書く。版が 1 でなければ旗を書かずに ERROR_UNKNOWN_REVISION で FALSE、1 なら旗を 16 ビットで書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 版を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_control(ctx: &mut Ctx<'_, '_, Advapi32>, (at, control, revision): (Va, Va, Va)) -> Result<Reply, End> {
    let head = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => Head::read(bytes),
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = ctx.write_or_raise(revision, &u32::from(head.revision).to_le_bytes())? {
        return Ok(reply);
    }
    if head.revision != REVISION {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE);
    }
    if let Err(reply) = ctx.write_or_raise(control, &head.control.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// 番地 `sid` の SID の長さ (NULL なら 0)。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 部分の数から決まる長さ @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32) -> Result<Result<u32, Reply>, End>)]
fn sid_room(ctx: &mut Ctx<'_, '_, Advapi32>, sid: u32) -> Result<Result<u32, Reply>, End> {
    if sid == 0 {
        return Ok(Ok(0));
    }
    Ok(part_count(ctx, Va::new(sid))?.map(size))
}

/// 番地 `acl` の一覧の頭に書いた大きさ (無いか NULL なら 0)。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 頭の大きさの欄 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Option<u32>) -> Result<Result<u32, Reply>, End>)]
fn list_room(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Option<u32>) -> Result<Result<u32, Reply>, End> {
    let Some(acl) = acl.filter(|acl| *acl != 0) else { return Ok(Ok(0)) };
    Ok(ctx.read_or_raise::<[u8; 2]>(Va::new(acl).wrapping_add(2))?.map(|size| u32::from(u16::from_le_bytes(size))))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 頭の 20 バイトに、NULL でない所有者と組の SID の長さと、ある NULL でない一覧の頭の大きさ (4 の倍数に切り上げる) を足した値。版と中身は確かめず、最後のエラーは変えない @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn get_security_descriptor_length(ctx: &mut Ctx<'_, '_, Advapi32>, (at,): (Va,)) -> Result<Reply, End> {
    // 制御の旗から読む。
    if let Err(reply) = ctx.read_or_raise::<[u8; 2]>(at.wrapping_add(2))? {
        return Ok(reply);
    }
    let head = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => Head::read(bytes),
        Err(reply) => return Ok(reply),
    };
    let mut length = Length::HEAD;
    for sid in [head.principal(At(at.get()), Principal::Owner), head.principal(At(at.get()), Principal::Group)] {
        let size = match sid_room(ctx, sid)? {
            Ok(size) => size,
            Err(reply) => return Ok(reply),
        };
        length = length.holding(size);
    }
    for list in [List::Sacl, List::Dacl] {
        let size = match list_room(ctx, head.list(At(at.get()), list))? {
            Ok(size) => size,
            Err(reply) => return Ok(reply),
        };
        length = length.holding(size);
    }
    Ok(Reply::Return(length.0))
}

/// # 契約
/// - 拒む: 一覧の項目の中身による一覧は `Unsupported`
/// - 後: 版が 1 で、NULL でない所有者と組が正しい SID で、ある NULL でない一覧が正しければ TRUE (最後のエラーは変えない)。他は (NULL も読めない記述子も) ERROR_INVALID_SECURITY_DESCR で FALSE @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn is_valid_security_descriptor(ctx: &mut Ctx<'_, '_, Advapi32>, (at,): (Va,)) -> Result<Reply, End> {
    if holds(ctx, at)? { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE) }
}

/// 記述子 `at` が正しいか。
///
/// # 契約
/// - 拒む: 一覧の項目の中身による一覧は `Unsupported`、kome の失敗は `End`
/// - 後: 版・所有者・組・二つの一覧の全てが正しければ真 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<bool, End>)]
fn holds(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<bool, End> {
    let Ok(bytes) = abi::read_value::<[u8; 20]>(ctx.process(), ctx.env(), at).or_fault()? else { return Ok(false) };
    let head = Head::read(bytes);
    if head.revision != REVISION {
        return Ok(false);
    }
    for sid in [head.principal(At(at.get()), Principal::Owner), head.principal(At(at.get()), Principal::Group)] {
        if sid != 0 && read_valid(ctx, Va::new(sid))?.is_none() {
            return Ok(false);
        }
    }
    for list in [List::Dacl, List::Sacl] {
        if let Some(acl) = head.list(At(at.get()), list).filter(|acl| *acl != 0)
            && valid_acl(ctx, "IsValidSecurityDescriptor", Va::new(acl))?.is_none()
        {
            return Ok(false);
        }
    }
    Ok(true)
}
