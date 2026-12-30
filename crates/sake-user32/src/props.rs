//! ウィンドウのプロパティの表の行と、ほかの関数が使うプロパティの出し入れ。規則と処理は [`sake_user32_core::props`]。

use sake::end::End;
use sake::win::api::{Api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::step::Guest;
use sake_kernel32_core::atoms::Atoms;
use sake_user32_core::props::calls::{self, Properties};
use sake_user32_core::props::walk::{EnumPropsA, EnumPropsExA, EnumPropsExW, EnumPropsW};
use sake_user32_core::props::Prop;
use sake_user32_core::stray::Strays;

use super::Hwnd;
use crate::User;
use crate::cases::User32Case;

/// プロパティの関数の借りる状態。
fn properties<'a>(ctx: &'a mut Ctx<'_, '_, User>) -> Properties<'a> {
    let code_page = ctx.core().code_page;
    let (user, core, atoms, env) = ctx.lent_with_atoms();
    let guest = Guest::new(env, core.process);
    let strays = Strays { combo: &user.inherited, ime: &user.ime_windows };
    Properties { guest, code_page, atoms, props: &mut user.props, windows: &user.windows, strays }
}

/// プロパティの関数。
pub static APIS: [Api; 10] = [
    row!(User32, "SetPropA", pure(properties) calls::set_prop_a),
    row!(User32, "SetPropW", pure(properties) calls::set_prop_w),
    row!(User32, "GetPropA", pure(properties) calls::get_prop_a),
    row!(User32, "GetPropW", pure(properties) calls::get_prop_w),
    row!(User32, "RemovePropA", pure(properties) calls::remove_prop_a),
    row!(User32, "RemovePropW", pure(properties) calls::remove_prop_w),
    row!(User32, "EnumPropsA", step(properties) EnumPropsA),
    row!(User32, "EnumPropsW", step(properties) EnumPropsW),
    row!(User32, "EnumPropsExA", step(properties) EnumPropsExA),
    row!(User32, "EnumPropsExW", step(properties) EnumPropsExW),
];

/// ウィンドウ `hwnd` の、名前 `name` のプロパティのデータ。
///
/// # 契約
/// - 後: ウィンドウかプロパティが無ければ `None` @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn named(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, name: &str) -> Option<u32> {
    let atom = super::needs::find_atom(ctx, &name.encode_utf16().collect::<Vec<u16>>())?;
    ctx.dll().props.find(hwnd, atom).map(|prop| prop.data)
}

/// ウィンドウ `hwnd` に、名前 `name` のプロパティ `data` を足す。
///
/// # 契約
/// - 拒む: アトムの番号が尽きれば `End`、ウィンドウが無ければ内部の不変条件の違反
/// - 後: グローバルのアトムを足し、そのアトムのプロパティを置く @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn attach(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, name: &str, data: u32) -> Result<(), End> {
    let atom = super::needs::add_atom(ctx, &name.encode_utf16().collect::<Vec<u16>>()).ok_or(unsupported("RegisterDragDrop", User32Case::AtomsExhausted))?;
    let user = ctx.dll_mut();
    user.windows.get(&hwnd).ok_or(unsupported("RegisterDragDrop", User32Case::MissingWindow))?;
    user.props.set(hwnd, Prop { atom, data, named: true });
    Ok(())
}

/// ウィンドウ `hwnd` の、名前 `name` のプロパティを外してデータを返し、グローバルのアトムの参照を一つ減らす。
///
/// # 契約
/// - 後: ウィンドウかプロパティが無ければ `None` @test(sake::guests dragdrop::the_default_host_matches_windows)
pub(crate) fn detach(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, name: &str) -> Option<u32> {
    let atom = super::needs::find_atom(ctx, &name.encode_utf16().collect::<Vec<u16>>())?;
    let removed = ctx.dll_mut().props.remove(hwnd, atom)?;
    super::needs::delete_atom(ctx, atom);
    Some(removed.data)
}

/// ウィンドウ `hwnd` を忘れ ([`User::forget`])、そのプロパティを放す ([`release_props`] と [`super::needs::release_props`])。
///
/// # 契約
/// - 拒む: 無いウィンドウは `None`
/// - 後: ウィンドウとプロパティが無くなる @test(sake::guests richedit::the_default_host_matches_windows)
pub(crate) fn forget_window(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Option<()> {
    let (user, surfaces, _) = super::needs::surfaces(ctx);
    let released = user.forget(surfaces, hwnd)?;
    super::needs::release_props(ctx, &released);
    Some(())
}

/// 壊したウィンドウのプロパティのうち、名前で付けたものの分だけグローバルのアトムの参照の数を減らす。
///
/// # 契約
/// - 後: 名前で付けたプロパティごとに、そのアトムの参照の数を一つ減らす @test(sake::translated guest::atoms::the_translated_run_matches_windows)
#[flux_rs::spec(fn(&mut Atoms, &[Prop]))]
pub(crate) fn release_props(atoms: &mut Atoms, props: &[Prop]) {
    for prop in props {
        if prop.named {
            atoms.delete(prop.atom);
        }
    }
}
