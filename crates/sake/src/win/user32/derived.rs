//! システムのクラスを引き継いだゲストのクラスのウィンドウ (Delphi の CreateSubClass)。
//!
//! ゲストは GetClassInfoA で得た手続きを CallWindowProcA で呼ぶ。ウィンドウはゲストのクラスのもの ([`super::Role::Guest`]) のままで、元の手続きの
//! 持つ状態 (見出し・一覧・フォント) は、WM_CREATE から WM_NCDESTROY までここに覚える。測ったのは、隠れた親の中の隠れたウィンドウ
//! (guest/qlieconf.golden・sysclass.golden) だけ。

pub(in crate::win) mod combo;
pub(in crate::win) mod tab;

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::User;
use crate::win::Reply;
use super::{Family, Hwnd, Role};

/// 引き継いだウィンドウの、元の手続きの状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Derived {
    /// SysTabControl32。
    Tab(tab::Tab),
    /// ComboBox。
    Combo(combo::Combo),
}

/// 元の手続きを呼んだウィンドウ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Holder {
    /// ウィンドウ。
    hwnd: Hwnd,
    /// 親。
    parent: Hwnd,
    /// 様式。
    style: u32,
}

/// 元の手続き `api` を呼んだ、引き継いだクラスの隠れた子のウィンドウ `hwnd`。
///
/// # 契約
/// - 拒む: ゲストのクラスの子でないか、見えるウィンドウ (Windows で測っていない) なら `End`
/// - 後: そのウィンドウと親と様式 @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, &str, u32) -> Result<Holder, End>)]
fn holder(user: &User, api: &'static str, hwnd: u32) -> Result<Holder, End> {
    let window = user.window(hwnd).filter(|window| window.role == Role::Guest).ok_or(unsupported(api, User32Case::ControlProcOnOtherWindow))?;
    let Family::Child { parent, .. } = window.family else {
        return Err(unsupported(api, User32Case::ControlProcOnOtherWindow));
    };
    if super::family::shown(user, Hwnd(hwnd)) {
        return Err(unsupported(api, User32Case::VisibleControlRepaint));
    }
    Ok(Holder { hwnd: Hwnd(hwnd), parent, style: window.style })
}

/// 元の手続きが読まない、アプリケーションの間の番号 (WM_APP から 0xBFFF) のメッセージか。Delphi の VCL は、親へ来た知らせを
/// 0xBC00 を足した番号 (CN_BASE) で子へ返し、子は処理しない番号を元の手続きへ渡す。
///
/// # 契約
/// - 後: 番号が 0x8000 から 0xBFFF なら真 @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_application_message)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32) -> bool)]
const fn application(message: u32) -> bool {
    message >= 0x8000 && message <= 0xBFFF
}

/// 引き継いだウィンドウの作成で測った様式か: WS_CHILD と、WS_CLIPSIBLINGS・WS_CLIPCHILDREN・WS_TABSTOP のどれかと、クラスの様式 `own`。
///
/// # 契約
/// - 後: 他の様式のビットがなく、下の 16 ビットが `own` なら真 @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_derived_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを比べるだけ)
#[must_use]
#[flux_rs::spec(fn(u32, u32) -> bool)]
const fn measured_style(style: u32, own: u32) -> bool {
    const OPTIONAL: u32 = 0x0600_0000 | 0x0001_0000;
    style & !OPTIONAL == super::family::WS_CHILD | own
}

/// ゲストの文字列を終わりの 0 の前まで読む。
///
/// # 契約
/// - 拒む: NULL か、32767 バイトを超える文字列なら `End`
/// - 後: 文字列のバイト。読めなければ access violation の答え
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリを読むだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, u32) -> Result<Result<Vec<u8>, Reply>, End>)]
fn text_at(ctx: &mut Ctx<'_, '_, User>, api: &'static str, addr: u32) -> Result<Result<Vec<u8>, Reply>, End> {
    const LIMIT: usize = 0x7FFF;
    if addr == 0 {
        return Err(unsupported(api, User32Case::UnmeasuredNull));
    }
    let at = ctx.at();
    abi::read_name(ctx.core().process, ctx.env(), Va::new(addr), LIMIT, unsupported(api, User32Case::ControlTextTooLong)).or_raise(at)
}

/// `hwnd` が、引き継いだコンボボックスの開く一覧 (ComboLBox) の番号か。
///
/// # 契約
/// - 後: 一覧の番号なら真 @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[must_use]
#[flux_rs::spec(fn(&User, Hwnd) -> bool)]
pub(super) fn is_list(user: &User, hwnd: Hwnd) -> bool {
    user.derived.values().any(|state| matches!(state, Derived::Combo(combo) if combo.list == hwnd))
}

/// ウィンドウの番号 `hwnd` が、コンボボックスの開く一覧なら止める。一覧は Windows では本当のウィンドウだが、中身を測っていない。
///
/// # 契約
/// - 拒む: 引き継いだコンボボックスの一覧の番号なら `End`
/// - 後: 他の番号なら何もしない @test(sake::guests qlieconf::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<(), End>)]
pub(super) fn refuse_list(user: &User, hwnd: Hwnd) -> Result<(), End> {
    if is_list(user, hwnd) {
        return Err(unsupported("ComboLBox", User32Case::ComboListWindow));
    }
    Ok(())
}

/// 引き継いだコンボボックスの開く一覧のウィンドウがあるか。
///
/// # 契約
/// - 後: 引き継いだコンボボックスが一つでもあれば真 @test(sake::guests qlieconf::the_default_host_matches_windows)
#[must_use]
pub(super) fn has_list(user: &User) -> bool {
    user.derived.values().any(|state| matches!(state, Derived::Combo(_)))
}

#[cfg(kani)]
mod proofs;
