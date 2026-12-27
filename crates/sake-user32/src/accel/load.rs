//! 資源のアクセラレータの表を読む LoadAcceleratorsA・W。

use sake::end::End;
use sake::guest::Va;
use sake::pe::Key;
use sake::win::api::unsupported;
use sake::win::args::Hinstance;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::Reply;
use sake_user32_core::accel::rows::parse;

use crate::User;
use crate::cases::User32Case;
use crate::rescursor::{resource_key, table_bytes, wide_resource_key};

/// アクセラレータの表の資源の種類 (RT_ACCELERATOR)。
const RT_ACCELERATOR: u16 = 9;

/// 名前で引いた資源の表を読む。
///
/// # 契約
/// - 拒む: [`table_bytes`]・[`parse`] の拒むもの、ハンドルが尽きれば `End`
/// - 後: 在る表は (モジュール, 名前) ごとの共有のハンドルを返し、最後のエラーは変えない。無い表は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests accel::the_default_host_matches_windows) @test(sake::guests accelmake::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (u32, Key)) -> Result<Reply, End>)]
fn load(ctx: &mut Ctx<'_, '_, User>, api: &'static str, name: (u32, Key)) -> Result<Reply, End> {
    if let Some(handle) = ctx.dll_mut().accels.reload(&name) {
        return Ok(Reply::Return(handle));
    }
    let (_, core, env) = ctx.parts();
    let Some((_, bytes)) = table_bytes(core, env, api, name.0, RT_ACCELERATOR, &name.1)? else {
        return ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0);
    };
    let rows = parse(&bytes).map_err(|case| unsupported(api, case))?;
    let handle = ctx.dll_mut().accels.insert_loaded(name, rows).ok_or(unsupported(api, User32Case::AcceleratorHandlesExhausted))?;
    Ok(Reply::Return(handle))
}

/// 資源のアクセラレータの表を ANSI の名前で読む。
///
/// # 契約
/// - 拒む: [`resource_key`]・[`load`] の拒むものなら `End`
/// - 後: モジュールが NULL なら実行ファイル。在る表は (モジュール, 名前) ごとの共有のハンドルを返し、最後のエラーは変えない。無い表は NULL と ERROR_RESOURCE_NAME_NOT_FOUND @test(sake::guests accel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
pub(super) fn load_accelerators_a(ctx: &mut Ctx<'_, '_, User>, args: (Hinstance, Va)) -> Result<Reply, End> {
    const API: &str = "LoadAcceleratorsA";
    match resource_key(ctx, API, args)? {
        Ok(name) => load(ctx, API, name),
        Err(reply) => Ok(reply),
    }
}

/// 資源のアクセラレータの表を UTF-16 の名前で読む。
///
/// # 契約
/// - 拒む: [`wide_resource_key`]・[`load`] の拒むものなら `End`
/// - 後: LoadAcceleratorsA と同じ表なら同じハンドル。"#7" は番号 7 @test(sake::guests accelmake::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hinstance, Va)) -> Result<Reply, End>)]
pub(super) fn load_accelerators_w(ctx: &mut Ctx<'_, '_, User>, args: (Hinstance, Va)) -> Result<Reply, End> {
    const API: &str = "LoadAcceleratorsW";
    match wide_resource_key(ctx, API, args)? {
        Ok(name) => load(ctx, API, name),
        Err(reply) => Ok(reply),
    }
}
