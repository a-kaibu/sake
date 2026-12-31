//! 実行ファイルと DLL の資源の在りか。アイコンとカーソルを読む処理は [`sake_user32_core::iconload`]。

use core::fmt::Debug;

use sake::win::args::Hinstance;
use crate::cases::User32Case;
use sake_kernel32::resname::{Hash, key_of, one_language, wide_key_of};
use sake::win::abi::{self, Guest};
use sake_user32_core::icon::IMAGE_LIMIT;
use sake_user32_core::iconload::{ResourceAsk, ResourceReply};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::pe::{Data, Key};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Core, Env, Reply};
use super::{Encoding, User};

mod tableask;

/// モジュール `module` の資源の、言語が一つの在りか。
///
/// # 契約
/// - 拒む: 資源のディレクトリの無いモジュールか、複数の言語なら `End`
/// - 後: 一つの言語の在りか、無ければ `None` @test(sake::translated guest::rescursor::the_translated_run_matches_windows)
pub(super) fn single(core: &Core, api: &'static str, module: u32, kind: u16, name: &Key) -> Result<Option<Data>, End> {
    let Ok(Some(resources)) = core.resources_of(module) else {
        return Err(unsupported(api, User32Case::ModuleWithoutResources));
    };
    one_language(api, resources.languages(&Key::Id(kind), name))
}

/// 資源を引く関数のモジュール (NULL なら実行ファイル) と名前の引数を読む。
///
/// # 契約
/// - 拒む: [`key_of`] の拒むものなら `End`
/// - 後: (モジュール、名前) か、名前を読めなかったときの access violation の答え @test(sake::guests accel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hinstance, Va)) -> Result<Result<(u32, Key), Reply>, End>)]
pub(super) fn resource_key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (module, name): (Hinstance, Va)) -> Result<Result<(u32, Key), Reply>, End> {
    let module = if module.0 == 0 { ctx.core().image_base } else { module.0 };
    let at = ctx.at();
    Ok(key_of(ctx.process(), ctx.env(), at, api, name.get(), Hash::Refuse)?.map(|key| (module, key)))
}

/// [`resource_key`] の、UTF-16 の名前のもの ("#" と十進の数は番号)。
///
/// # 契約
/// - 拒む: [`wide_key_of`] の拒むものなら `End`
/// - 後: (モジュール、名前) か、名前を読めなかったときの access violation の答え @test(sake::guests accelmake::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, (Hinstance, Va)) -> Result<Result<(u32, Key), Reply>, End>)]
pub(super) fn wide_resource_key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, (module, name): (Hinstance, Va)) -> Result<Result<(u32, Key), Reply>, End> {
    let module = if module.0 == 0 { ctx.core().image_base } else { module.0 };
    let at = ctx.at();
    Ok(wide_key_of(ctx.process(), ctx.env(), at, api, name.get(), Hash::Number)?.map(|key| (module, key)))
}

/// 呼んだ版 `encoding` の名前の読み方の [`resource_key`]。
///
/// # 契約
/// - 拒む: [`resource_key`] と [`wide_resource_key`] の拒むもの
/// - 後: A 版は [`resource_key`]、W 版は [`wide_resource_key`] の答え @test(sake::guests dialog::the_default_host_matches_windows) @test(sake::guests loadbitmapw::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Encoding, (Hinstance, Va)) -> Result<Result<(u32, Key), Reply>, End>)]
pub(super) fn encoded_resource_key(ctx: &mut Ctx<'_, '_, User>, api: &'static str, encoding: Encoding, args: (Hinstance, Va)) -> Result<Result<(u32, Key), Reply>, End> {
    match encoding {
        Encoding::Ansi => resource_key(ctx, api, args),
        Encoding::Wide => wide_resource_key(ctx, api, args),
    }
}

/// 表の資源 (アクセラレータの表・メニュー) の読む最も大きいバイト数。
const TABLE_LIMIT: u32 = 0x1_0000;

/// モジュール `module` の種類 `kind`・名前 `name` の表の資源 (言語が一つ) の内容のバイト。
///
/// # 契約
/// - 拒む: [`single`] の拒むもの、[`TABLE_LIMIT`] を超えるか読めない内容なら `End`
/// - 後: 在れば内容の番地とバイト、無ければ `None` @test(sake::guests accel::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Core, &mut Env, &str, u32, u16, &Key) -> Result<Option<(u32, Vec<u8>)>, End>)]
pub(super) fn table_bytes(core: &Core, env: &mut Env<'_>, api: &'static str, module: u32, kind: u16, name: &Key) -> Result<Option<(u32, Vec<u8>)>, End> {
    let Some(data) = single(core, api, module, kind, name)? else {
        return Ok(None);
    };
    if data.size > TABLE_LIMIT {
        return Err(unsupported(api, User32Case::TableResourceTooLarge));
    }
    let mut bytes = vec![0u8; sake::guest::host_len(data.size)];
    let at = sake_user32_core::masks::Rva { base: module, offset: data.rva }.address();
    if abi::read_into(core.process, env, Va::new(at), &mut bytes).or_fault()?.is_err() {
        return Err(unsupported(api, User32Case::UnreadableTableResource));
    }
    Ok(Some((at, bytes)))
}

/// モジュール `module` の資源の内容のバイト。
///
/// # 契約
/// - 拒む: [`IMAGE_LIMIT`] を超えるか読めない内容なら `End`
/// - 後: 内容のバイト @test(sake::translated guest::rescursor::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&Core, &mut Env, &str, u32, Data) -> Result<Vec<u8>, End>)]
fn bytes_of(core: &Core, env: &mut Env<'_>, api: &'static str, module: u32, data: Data) -> Result<Vec<u8>, End> {
    if data.size > IMAGE_LIMIT {
        return Err(unsupported(api, User32Case::CursorResourceTooLarge));
    }
    let Ok(bytes) = abi::read_vec(core.process, env, Va::new(sake_user32_core::masks::Rva { base: module, offset: data.rva }.address()), sake::guest::host_len(data.size)).or_fault()? else {
        return Err(unsupported(api, User32Case::UnreadableCursorResource));
    };
    Ok(bytes)
}

impl Carry<User> for ResourceAsk {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<ResourceReply, N>, End> {
        let api = keep.api();
        let reply = match self {
            ResourceAsk::Directory { module } => ResourceReply::Present(ctx.core().resources_of(module).or(Err(unsupported(api, User32Case::NotImageHandle)))?.is_some()),
            ResourceAsk::Exists { module, kind, key } => ResourceReply::Present(single(ctx.core(), api, module, kind, &key)?.is_some()),
            ResourceAsk::Bytes { module, kind, key } => {
                let (_, core, env) = ctx.parts();
                let found = single(core, api, module, kind, &key)?;
                ResourceReply::Bytes(found.map(|data| bytes_of(core, env, api, module, data)).transpose()?)
            }
        };
        Ok(Carried::Now(reply, keep))
    }

    fn received(_: Arrived<'_>) -> Result<ResourceReply, End> {
        Err(state("その場で済む資源の尋ねに、済んだ知らせが届いた"))
    }
}
