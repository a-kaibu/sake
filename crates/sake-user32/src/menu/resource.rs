//! 雛形からメニューを作る関数の表の行と借りる状態、資源の表を引く頼み、クラスのメニュー (CreateWindowExA)。雛形の読み方は
//! [`sake_user32_core::menu::template`]、関数の処理は [`sake_user32_core::menu::load`]。

use core::fmt::Debug;

use sake::end::End;
use sake::pe::Key;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep, ended};
use sake_save::Save;
use sake_user32_core::classes::MenuName;
use sake_user32_core::menu::load::{self, Found, LoadMenu, Loading, MenuResource};
use sake_user32_core::menu::template;

use crate::User;
use crate::cases::User32Case;
use crate::frame::FirstUse;
use crate::rescursor::table_bytes;

/// 雛形からメニューを作る関数。
pub static APIS: [Api; 4] = [
    row!(User32, "LoadMenuA", narrow step(loading) LoadMenu<false>, FirstUse::CALLED),
    row!(User32, "LoadMenuW", step(loading) LoadMenu<true>, FirstUse::CALLED),
    row!(User32, "LoadMenuIndirectA", narrow pure(loading) load::load_menu_indirect, FirstUse::CALLED),
    row!(User32, "LoadMenuIndirectW", narrow pure(loading) load::load_menu_indirect, FirstUse::CALLED),
];

/// メニューの資源の種類 (RT_MENU)。
const RT_MENU: u16 = 4;
/// 雛形からメニューを作る関数の借りる状態。
fn loading<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Loading<'a> {
    let process = ctx.process();
    let (user, _, _, env) = ctx.layers();
    Loading { menus: &mut user.menus, guest: Guest::new(env, process) }
}

impl Carry<User> for MenuResource {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, User>, keep: Keep<N>) -> Result<Carried<Option<Found>, N>, End> {
        let module = if self.module == 0 { ctx.core().image_base } else { self.module };
        let (_, core, env) = ctx.parts();
        let found = table_bytes(core, env, keep.api(), module, RT_MENU, &self.key)?;
        Ok(Carried::Now(found, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Option<Found>, End> {
        Err(state("その場で済むメニューの資源の尋ねに、済んだ知らせが届いた"))
    }
}

/// `at` から続けて読める雛形のバイト (ダイアログの雛形)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: [`load::readable`] のバイト @test(sake::guests dlgindirect::the_default_host_matches_windows) @test(sake::guests dlgcreateindirect::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, u32) -> Result<Vec<u8>, End>)]
pub(crate) fn readable(ctx: &mut Ctx<'_, '_, User>, at: u32) -> Result<Vec<u8>, End> {
    let process = ctx.process();
    load::readable(&mut Guest::new(ctx.env(), process), at).map_err(|halt| ended("DialogBoxIndirectParam", halt))
}

/// モジュール `module` のメニューの資源 `key` から新しいメニューを作る (LoadMenuA とクラスのメニュー)。
///
/// # 契約
/// - 拒む: [`table_bytes`]・[`build`] の拒むもの、知らない版の資源なら `End`
/// - 後: 在れば新しいメニュー (サブメニューも新しく作る) のハンドル、無ければ `None` (最後のエラーは変えない) @test(sake::guests menu::the_default_host_matches_windows) @test(sake::guests classmenu::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &Key) -> Result<Option<u32>, End>)]
pub(crate) fn load_resource_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, module: u32, key: &Key) -> Result<Option<u32>, End> {
    let (_, core, env) = ctx.parts();
    let Some((base, bytes)) = table_bytes(core, env, api, module, RT_MENU, key)? else {
        return Ok(None);
    };
    template::build(&mut ctx.dll_mut().menus, base, &bytes).map_err(|case| unsupported(api, case))?.map(Some).ok_or(unsupported(api, User32Case::UnknownMenuVersion))
}

/// クラス (モジュール `module`) のメニューの名前 `name` のメニューを作る (CreateWindowExA)。
///
/// # 契約
/// - 拒む: [`load_resource_menu`] の拒むもの、資源のディレクトリの無いモジュール、名前つきのメニューの資源のあるモジュールの ASCII でない名前 (綴りの比べ方を測っていない) なら `End`
/// - 後: 鍵の名前は [`load_resource_menu`] と同じ。ASCII でない名前は、名前つきのメニューの資源が無いのでどれとも一致せず `None` @test(sake::guests classmenu::the_default_host_matches_windows) @test(sake::guests classnomenu::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`load_resource_menu`] の失敗
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32, &MenuName) -> Result<Option<u32>, End>)]
pub(crate) fn load_class_menu(ctx: &mut Ctx<'_, '_, User>, api: &'static str, module: u32, name: &MenuName) -> Result<Option<u32>, End> {
    match name {
        MenuName::Key(key) => load_resource_menu(ctx, api, module, key),
        MenuName::NonAscii(_) => {
            let Ok(Some(resources)) = ctx.core().resources_of(module) else {
                return Err(unsupported(api, User32Case::ModuleWithoutResources));
            };
            for (kind, entry) in resources.all().map(|(pair, _)| pair) {
                if *kind == Key::Id(RT_MENU) && matches!(entry, Key::Name(_)) {
                    return Err(unsupported(api, User32Case::NonAsciiMenuName));
                }
            }
            Ok(None)
        }
    }
}
