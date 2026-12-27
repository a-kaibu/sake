//! セキュリティ記述子 (advapi32 の `InitializeSecurityDescriptor`・`SetSecurityDescriptorDacl`・`GetSecurityDescriptorOwner` など)。
//!
//! 記述子は 20 バイトの頭 (版・0・制御の旗・所有者・組・システムの一覧・許可の一覧) で、欄は番地か、自分に続く形 (SE_SELF_RELATIVE)
//! なら記述子の先頭からの距離。答えは Windows 実機 (guest/acls.golden) のとおり。

mod measure;

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, FALSE, TRUE};
use sake::win::args::{Bool32, Revision};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::descriptor::{At, Head, List, Principal, REVISION};

use crate::Advapi32;

use self::measure::{get_security_descriptor_length, is_valid_security_descriptor};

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
/// - 失敗: 変えうる ctx — 前の値を書いた後で止まる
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
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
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
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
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
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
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
/// - 失敗: 変えうる ctx — 版を書いた後で止まる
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
