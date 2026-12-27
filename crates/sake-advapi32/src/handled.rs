//! ハンドルで引くセキュリティの advapi32 の `GetSecurityInfo`・`SetSecurityInfo`。
//!
//! 触れてよいかは記述子でなくハンドルを開いたときの権利で決まる。断る順、出力と最後のエラーへの触れ方は Windows の実機の答え
//! (guest/handlesec.golden)。対象はファイルとフォルダーで、イベントは測った答え (空の記述子と、置けないこと) を返す。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{Flags, Number, Psid};
use sake::win::portable::WordOut;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::Handle;
use sake_kernel32::secured::{Held, held};
use sake_advapi32_core::inherit::{Owners, Record};

use crate::Advapi32;
use crate::cases::Advapi32Case;
use crate::named::{DACL, GROUP, LABEL, OWNER, Outputs, PROTECTED, SACL, UNPROTECTED, answered, apply, change, deliver, of_file};

/// ハンドルで引く関数。
pub static APIS: [Api; 2] = [api!(Advapi32, "GetSecurityInfo", portable get), api!(Advapi32, "SetSecurityInfo", portable set)];

/// `GetSecurityInfo(ハンドル, 種類, 部分, 所有者, 組, DACL, SACL, 記述子)` の引数。
type Get = (Handle, Number, Flags, WordOut, WordOut, WordOut, WordOut, WordOut);
/// `SetSecurityInfo(ハンドル, 種類, 部分, 所有者, 組, DACL, SACL)` の引数。
type Set = (Handle, Number, Flags, Psid, Psid, Va, Va);

const NO_SECURITY: WinError = WinError::code::<1350>();

/// 呼び出しの最後のエラーにもする失敗。
fn refused(ctx: &mut Ctx<'_, '_, Advapi32>, error: WinError) -> Result<Reply, End> {
    ctx.set_last_error(error)?;
    Ok(answered(error))
}

/// # 契約
/// - 拒む: ファイルの他の種類の対象、イベントの DACL の他、ほかのもののハンドルは `Unsupported`
/// - 後: NULL のハンドルは ERROR_INVALID_HANDLE (何にも触れない)、受け取り先がどれも NULL なら ERROR_INVALID_PARAMETER。他は引く部分の
///   受け取り先と記述子の受け取り先を NULL にし、知らない種類は ERROR_INVALID_PARAMETER、開いていないハンドルは ERROR_INVALID_HANDLE、
///   READ_CONTROL の無いハンドルと SACL は ERROR_ACCESS_DENIED @test(sake::guests handlesec::the_default_host_matches_windows)
fn get(ctx: &mut Ctx<'_, '_, Advapi32>, (handle, kind, info, owner, group, dacl, sacl, out): Get) -> Result<Reply, End> {
    const API: &str = "GetSecurityInfo";
    let info = info.0;
    if handle.0 == 0 {
        return Ok(answered(WinError::INVALID_HANDLE));
    }
    let asked = Outputs { info, places: [owner, group, dacl, sacl], descriptor: out };
    if let Err(reply) = asked.blank(ctx)? {
        return Ok(reply);
    }
    if let Err(reply) = of_file(API, kind.0, info, OWNER | GROUP | DACL | SACL | LABEL)? {
        return Ok(reply);
    }
    match held(ctx.core(), handle) {
        Held::Nothing => refused(ctx, WinError::INVALID_HANDLE),
        Held::Event if info == DACL => {
            // 中身の無い記述子を返し、最後のエラーは ERROR_INVALID_HANDLE。
            let reply = deliver(ctx, API, &Record::root(Owners { owner: &[], group: &[] }), 0, [owner, group, dacl], out)?;
            ctx.set_last_error(WinError::INVALID_HANDLE)?;
            Ok(reply)
        }
        Held::Event | Held::Other => Err(unsupported(API, Advapi32Case::OtherSecuredObject)),
        Held::File { path, node, rights } => {
            // SACL を読む権利 (ACCESS_SYSTEM_SECURITY) を持つハンドルは開けない。
            if info & SACL != 0 || (info != 0 && !rights.read_control) {
                return refused(ctx, WinError::ACCESS_DENIED);
            }
            let record = ctx.core().files.security(&path, node).ok_or_else(|| unsupported(API, Advapi32Case::UnmeasuredInheritance))?;
            deliver(ctx, API, &record, info, [owner, group, dacl], out)
        }
    }
}

/// # 契約
/// - 拒む: ファイルの他の種類の対象、ラベル、ファイルでもイベントでもないもののハンドル、継承を測っていないものは `Unsupported`
/// - 後: NULL のハンドルは ERROR_INVALID_HANDLE、知らない種類と NULL の所有者と組は ERROR_INVALID_PARAMETER、正しくない DACL は
///   ERROR_INVALID_ACL。開いていないハンドルは ERROR_INVALID_HANDLE、イベントは ERROR_NO_SECURITY_ON_OBJECT。SACL と、DACL を
///   READ_CONTROL と WRITE_DAC の無いハンドルで、所有者と組を WRITE_OWNER の無いハンドルで置くのは ERROR_ACCESS_DENIED
///   @test(sake::guests handlesec::the_default_host_matches_windows)
fn set(ctx: &mut Ctx<'_, '_, Advapi32>, (handle, kind, info, owner, group, dacl, _sacl): Set) -> Result<Reply, End> {
    const API: &str = "SetSecurityInfo";
    let info = info.0;
    if handle.0 == 0 {
        return Ok(answered(WinError::INVALID_HANDLE));
    }
    if let Err(reply) = of_file(API, kind.0, info, OWNER | GROUP | DACL | SACL | PROTECTED | UNPROTECTED)? {
        return Ok(reply);
    }
    let change = match change(ctx, API, info, [Va::new(owner.0), Va::new(group.0), dacl])? {
        Ok(change) => change,
        Err(reply) => return Ok(reply),
    };
    if info & SACL != 0 {
        return refused(ctx, WinError::ACCESS_DENIED);
    }
    match held(ctx.core(), handle) {
        Held::Nothing => refused(ctx, WinError::INVALID_HANDLE),
        Held::Event => refused(ctx, NO_SECURITY),
        Held::Other => Err(unsupported(API, Advapi32Case::OtherSecuredObject)),
        Held::File { path, node, rights } => {
            let owning = change.owner.is_some() || change.group.is_some();
            let listing = change.list.is_some();
            if (owning && !rights.write_owner) || (listing && !(rights.write_dac && rights.read_control)) {
                return refused(ctx, WinError::ACCESS_DENIED);
            }
            let next = ctx.core().files.security(&path, node).ok_or_else(|| unsupported(API, Advapi32Case::UnmeasuredInheritance))?;
            apply(ctx, API, &path, next, change, info)
        }
    }
}
