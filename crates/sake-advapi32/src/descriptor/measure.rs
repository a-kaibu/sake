//! 記述子の長さと、正しさ。

use sake::win::args::Psd;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{FALSE, TRUE};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::descriptor::{At, Head, Length, List, Principal, REVISION};
use sake_advapi32_core::sid::size;

use crate::Advapi32;
use crate::acl::valid_acl;
use crate::sid::memory::{part_count, read_valid};

/// 番地 `sid` の SID の長さ (NULL なら 0)。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 部分の数から決まる長さ @test(sake::guests acls::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32) -> Result<Result<u32, Reply>, End>)]
pub(super) fn sid_room(ctx: &mut Ctx<'_, '_, Advapi32>, sid: u32) -> Result<Result<u32, Reply>, End> {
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Option<u32>) -> Result<Result<u32, Reply>, End>)]
pub(super) fn list_room(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Option<u32>) -> Result<Result<u32, Reply>, End> {
    let Some(acl) = acl.filter(|acl| *acl != 0) else { return Ok(Ok(0)) };
    Ok(ctx.read_or_raise::<[u8; 2]>(Va::new(acl).wrapping_add(2))?.map(|size| u32::from(u16::from_le_bytes(size))))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 頭の 20 バイトに、NULL でない所有者と組の SID の長さと、ある NULL でない一覧の頭の大きさ (4 の倍数に切り上げる) を足した値。版と中身は確かめず、最後のエラーは変えない @test(sake::guests acls::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Psd,)) -> Result<Reply, End>)]
pub(super) fn get_security_descriptor_length(ctx: &mut Ctx<'_, '_, Advapi32>, (at,): (Psd,)) -> Result<Reply, End> {
    let at = Va::new(at.0);
    // 制御の旗から読む。
    if let Err(reply) = ctx.read_or_raise::<[u8; 2]>(at.wrapping_add(2))? {
        return Ok(reply);
    }
    let head = match super::read_head(ctx, at)? {
        Ok(head) => head,
        Err(reply) => return Ok(reply),
    };
    let mut length = if ctx.view().is_wide() && !head.relative() { Length::WIDE_HEAD } else { Length::HEAD };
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Psd,)) -> Result<Reply, End>)]
pub(super) fn is_valid_security_descriptor(ctx: &mut Ctx<'_, '_, Advapi32>, (at,): (Psd,)) -> Result<Reply, End> {
    let at = Va::new(at.0);
    if holds(ctx, at)? { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE) }
}

/// 記述子 `at` の頭。読めないか、番地が 4 GiB より先を指せば `None`。
///
/// # 契約
/// - 拒む: kome の失敗は `End`
/// - 後: [`super::read_head`] と同じ欄 @test(sake::guests x64secdesc::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Option<Head>, End>)]
fn peek_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<Option<Head>, End> {
    let Ok(bytes) = abi::read_value::<[u8; 20]>(ctx.process(), ctx.env(), at).or_fault()? else { return Ok(None) };
    let head = Head::read(bytes);
    if !ctx.view().is_wide() || head.relative() {
        return Ok(Some(head));
    }
    let Ok(bytes) = abi::read_value::<[u8; 40]>(ctx.process(), ctx.env(), at).or_fault()? else { return Ok(None) };
    Ok(Head::read_wide(bytes))
}

/// 記述子 `at` が正しいか。
///
/// # 契約
/// - 拒む: 一覧の項目の中身による一覧は `Unsupported`、kome の失敗は `End`
/// - 後: 版・所有者・組・二つの一覧の全てが正しければ真 @test(sake::guests acls::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<bool, End>)]
pub(super) fn holds(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<bool, End> {
    let Some(head) = peek_head(ctx, at)? else { return Ok(false) };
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
