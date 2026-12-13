//! 資源を引いて読む関数 (kernel32 の `FindResourceA`・`LoadResource`・`LockResource`・`SizeofResource`・
//! `FreeResource`, guest/findres.golden)。
//!
//! HRSRC はモジュールのイメージの中の葉 (`IMAGE_RESOURCE_DATA_ENTRY`) の番地、LoadResource の答えは内容の番地
//! (モジュール + 葉の OffsetToData)。LockResource はそれをそのまま返す。

use super::api::{Api, At, FALSE, api, unsupported};
use super::error::WinError;
use super::user::rescursor::{Hash, key_of, one_language};
use super::{Env, Reply, Windows};
use crate::end::End;
use crate::pe::Data;

/// 資源を引いて読む関数。
pub static APIS: [Api; 5] = [
    api!("kernel32", "FindResourceA", find_resource_a, 3),
    api!("kernel32", "LoadResource", load_resource, 2),
    api!("kernel32", "LockResource", lock_resource, 1),
    api!("kernel32", "SizeofResource", sizeof_resource, 2),
    api!("kernel32", "FreeResource", free_resource, 1),
];

/// # 契約
/// - 前: なし
/// - 拒む: `read_name` の拒む名前か種類、資源のディレクトリの無いモジュール、知らないモジュール、複数の言語の資源なら `Unsupported`
/// - 後: 在れば葉の番地を返し、最後のエラーは変えない。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で NULL。名前を読めなければアクセス違反 @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 名前を読むか最後のエラーを書く途中で止まる
fn find_resource_a(win: &mut Windows, env: &mut Env<'_>, at: At, [module, name, kind]: [u32; 3]) -> Result<Reply, End> {
    const API: &str = "FindResourceA";
    let module = if module == 0 { win.image_base } else { module };
    let name = match key_of(win, env, at, API, name, Hash::Number)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let kind = match key_of(win, env, at, API, kind, Hash::Number)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let resources = match win.resources_of(module) {
        Some(Some(resources)) => resources,
        // 実機は資源のディレクトリの無いモジュールでも graceful に失敗する (membad プローブの nores.self は 0)。
        // 実行ファイルでもゲストの DLL でもないハンドルも同じ — 例外も出ず ERROR_RESOURCE_DATA_NOT_FOUND
        // (membad プローブの frn.mod_one/mod_small/mod_stack は 0x714)。
        Some(None) | None => return win.fail(env, at.thread, WinError::RESOURCE_DATA_NOT_FOUND, 0),
    };
    if !resources.has_kind(&kind) {
        return win.fail(env, at.thread, WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    match one_language(resources.languages(&kind, &name), crate::win::nls::default_locale(win)) {
        Some(data) => Ok(Reply::Return(module.wrapping_add(data.entry))),
        None => win.fail(env, at.thread, WinError::RESOURCE_NAME_NOT_FOUND, 0),
    }
}

/// HRSRC `info` の指す、モジュール `module` の資源の在りか。
///
/// # 契約
/// - 前: なし
/// - 拒む: `info` がモジュールの資源の葉の番地でなければ `None`
/// - 後: その資源の在りか @test(sake::findres findres::the_default_host_matches_windows)
fn located(win: &Windows, module: u32, info: u32) -> Option<Data> {
    let module = if module == 0 { win.image_base } else { module };
    let entry = info.checked_sub(module)?;
    let Some(Some(resources)) = win.resources_of(module) else {
        return None;
    };
    for (_, _, languages) in resources.all() {
        for data in languages {
            if data.entry == entry {
                return Some(*data);
            }
        }
    }
    None
}

/// # 契約
/// - 前: なし
/// - 拒む: NULL でなく、モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容の番地を返し、最後のエラーは変えない。NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 最後のエラーを書く途中で止まる
fn load_resource(win: &mut Windows, env: &mut Env<'_>, at: At, [module, info]: [u32; 2]) -> Result<Reply, End> {
    // NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL (guest/findres.golden の load.null)。
    if info == 0 {
        return win.fail(env, at.thread, WinError::INVALID_PARAMETER, 0);
    }
    let Some(data) = located(win, module, info) else {
        return Err(unsupported("LoadResource", "資源の葉でない HRSRC"));
    };
    let module = if module == 0 { win.image_base } else { module };
    Ok(Reply::Return(module.wrapping_add(data.rva)))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: `data` をそのまま返し、最後のエラーは変えない @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn lock_resource(_: &mut Windows, _: &mut Env<'_>, _: At, [data]: [u32; 1]) -> Result<Reply, End> {
    Ok(Reply::Return(data))
}

/// # 契約
/// - 前: なし
/// - 拒む: モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容のバイト数を返し、最後のエラーは変えない @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn sizeof_resource(win: &mut Windows, _: &mut Env<'_>, _: At, [module, info]: [u32; 2]) -> Result<Reply, End> {
    let Some(data) = located(win, module, info) else {
        return Err(unsupported("SizeofResource", "資源の葉でない HRSRC"));
    };
    Ok(Reply::Return(data.size))
}

/// # 契約
/// - 前: なし
/// - 拒む: なし
/// - 後: FALSE を返し、最後のエラーは変えない @test(sake::findres findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
fn free_resource(_: &mut Windows, _: &mut Env<'_>, _: At, _: [u32; 1]) -> Result<Reply, End> {
    Ok(Reply::Return(FALSE))
}
