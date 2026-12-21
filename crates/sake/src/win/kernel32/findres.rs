//! 資源を引いて読む関数 (kernel32 の `FindResourceA`・`LoadResource`・`LockResource`・`SizeofResource`・
//! `FreeResource`, guest/findres.golden)。
//!
//! HRSRC はモジュールのイメージの中の葉 (`IMAGE_RESOURCE_DATA_ENTRY`) の番地、LoadResource の答えは内容の番地
//! (モジュール + 葉の OffsetToData)。LockResource はそれをそのまま返す。

use crate::win::cases::Kernel32Case;
use crate::win::api::{Api, FALSE, api, unsupported};
use crate::win::error::WinError;
use crate::win::user32::rescursor::{Hash, key_of, one_language, wide_key_of};
use crate::pe::Key;
use crate::win::Reply;
use crate::end::End;
use crate::pe::Data;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::needs;

/// 資源を引いて読む関数。
pub static APIS: [Api; 6] = [
    api!(Kernel32, "FindResourceA", find_resource_a),
    api!(Kernel32, "FindResourceW", find_resource_w),
    api!(Kernel32, "LoadResource", load_resource),
    api!(Kernel32, "LockResource", lock_resource),
    api!(Kernel32, "SizeofResource", sizeof_resource),
    api!(Kernel32, "FreeResource", free_resource),
];

/// # 契約
/// - 拒む: `read_name` の拒む名前か種類、資源のディレクトリの無いモジュール、知らないモジュール、複数の言語の資源なら `Unsupported`
/// - 後: 在れば葉の番地を返し、最後のエラーは変えない。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で NULL。互換層の kernel32 のハンドルは空の資源のディレクトリを持つものとする (membad プローブの frn.mod_k32)。名前を読めなければアクセス違反 @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn find_resource_a(ctx: &mut Ctx<'_, '_, Kernel32>, (module, name, kind): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "FindResourceA";
    let module = if module == 0 { ctx.core().image_base } else { module };
    let name = match key_of(ctx.process(), ctx.env(), at, API, name, Hash::Number)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let kind = match key_of(ctx.process(), ctx.env(), at, API, kind, Hash::Number)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    find(ctx, API, module, &name, &kind)
}

/// `FindResourceA` と同じく、名前と種類を UTF-16 で受ける。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒む名前か種類、資源のディレクトリの無いモジュール、知らないモジュール、複数の言語の資源なら `Unsupported`
/// - 後: `FindResourceA` と同じ (guest/findresw.golden の same_as_a) @test(sake::guests findresw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読むか最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn find_resource_w(ctx: &mut Ctx<'_, '_, Kernel32>, (module, name, kind): (u32, u32, u32)) -> Result<Reply, End> {
    let at = ctx.at();
    const API: &str = "FindResourceW";
    let module = if module == 0 { ctx.core().image_base } else { module };
    let name = match wide_key_of(ctx.process(), ctx.env(), at, API, name, Hash::Number)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    let kind = match wide_key_of(ctx.process(), ctx.env(), at, API, kind, Hash::Number)? {
        Ok(key) => key,
        Err(reply) => return Ok(reply),
    };
    find(ctx, API, module, &name, &kind)
}

/// モジュール `module` の種類 `kind`・名前 `name` の資源の葉を引く (FindResourceA・FindResourceW)。
///
/// # 契約
/// - 拒む: 資源のディレクトリの無いモジュール、知らないモジュール、複数の言語の資源なら `Unsupported`
/// - 後: 在れば葉の番地を返し、最後のエラーは変えない。種類が無ければ ERROR_RESOURCE_TYPE_NOT_FOUND、名前が無ければ ERROR_RESOURCE_NAME_NOT_FOUND で NULL @test(sake::guests findres::the_default_host_matches_windows) @test(sake::guests findresw::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: モジュールの番地はどの値でも (資源の表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, u32, &Key, &Key) -> Result<Reply, End>)]
fn find(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, module: u32, name: &Key, kind: &Key) -> Result<Reply, End> {
    // 実機の kernel32 は資源のディレクトリを持つ (中身は測っていないので空に置く) —
    // 無い種類は DATA ではなく TYPE_NOT_FOUND になる (membad プローブの frn.mod_k32 は 0x715)。
    let empty;
    let resources = match ctx.core().resources_of(module) {
        Ok(Some(resources)) => resources,
        Ok(None) => return Err(unsupported(api, Kernel32Case::ModuleWithoutResources)),
        Err(_) if needs::table_named(ctx, module).as_deref() == Some("kernel32") => {
            empty = crate::pe::Resources::default();
            &empty
        }
        Err(_) => return Err(unsupported(api, Kernel32Case::NotImageHandle)),
    };
    if !resources.has_kind(kind) {
        return ctx.fail(WinError::RESOURCE_TYPE_NOT_FOUND, 0);
    }
    match one_language(resources.languages(kind, name), ctx.core().code_page) {
        Some(data) => Ok(Reply::Return(module.wrapping_add(data.entry))),
        None => ctx.fail(WinError::RESOURCE_NAME_NOT_FOUND, 0),
    }
}

/// HRSRC `info` の指す、モジュール `module` の資源の在りか。
///
/// # 契約
/// - 拒む: `info` がモジュールの資源の葉の番地でなければ `None`
/// - 後: その資源の在りか @test(sake::guests findres::the_default_host_matches_windows)
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&Ctx<Kernel32>, u32, u32) -> Option<Data>)]
fn located(ctx: &Ctx<'_, '_, Kernel32>, module: u32, info: u32) -> Option<Data> {
    let module = if module == 0 { ctx.core().image_base } else { module };
    let entry = info.checked_sub(module)?;
    let Ok(Some(resources)) = ctx.core().resources_of(module) else {
        return None;
    };
    for (_, languages) in resources.all() {
        for data in languages {
            if data.entry == entry {
                return Some(*data);
            }
        }
    }
    None
}

/// # 契約
/// - 拒む: NULL でなく、モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容の番地を返し、最後のエラーは変えない。NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn load_resource(ctx: &mut Ctx<'_, '_, Kernel32>, (module, info): (u32, u32)) -> Result<Reply, End> {
    // NULL の HRSRC は ERROR_INVALID_PARAMETER で NULL (guest/findres.golden の load.null)。
    if info == 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    let Some(data) = located(ctx, module, info) else {
        return Err(unsupported("LoadResource", Kernel32Case::NotResourceLeaf));
    };
    let module = if module == 0 { ctx.core().image_base } else { module };
    Ok(Reply::Return(module.wrapping_add(data.rva)))
}

/// # 契約
/// - 拒む: なし
/// - 後: `data` をそのまま返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
const fn lock_resource(_: &mut Ctx<'_, '_, Kernel32>, (data,): (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(data))
}

/// # 契約
/// - 拒む: モジュールの資源の葉でない HRSRC なら `Unsupported`
/// - 後: 資源の内容のバイト数を返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32, u32)) -> Result<Reply, End>)]
fn sizeof_resource(ctx: &mut Ctx<'_, '_, Kernel32>, (module, info): (u32, u32)) -> Result<Reply, End> {
    let Some(data) = located(ctx, module, info) else {
        return Err(unsupported("SizeofResource", Kernel32Case::NotResourceLeaf));
    };
    Ok(Reply::Return(data.size))
}

/// # 契約
/// - 拒む: なし
/// - 後: FALSE を返し、最後のエラーは変えない @test(sake::guests findres::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (u32,)) -> Result<Reply, End>)]
const fn free_resource(_: &mut Ctx<'_, '_, Kernel32>, _: (u32,)) -> Result<Reply, End> {
    Ok(Reply::Return(FALSE))
}
