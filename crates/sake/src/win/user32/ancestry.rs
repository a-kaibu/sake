//! ウィンドウの木を辿る問い合わせ (user32 の `GetAncestor`・`IsChild`・`GetTopWindow`・`EnumChildWindows`)。
//!
//! Windows 実機 (guest/wintree.golden、親子と持ち主のある隠れたウィンドウの木) で測った規則:
//! - GetAncestor の GA_PARENT は子なら親、親の無いウィンドウはデスクトップ (持ち主では無い)。GA_ROOT は親を辿った一番上。GA_ROOTOWNER は
//!   GetParent の答え (子の親か、WS_POPUP の持ち主) を辿った一番上で、重なるウィンドウの持ち主へは進まない。他の番号は
//!   ERROR_INVALID_PARAMETER で 0。デスクトップの測った番号の答えは 0 で、最後のエラーは変えない。
//! - IsChild は WS_CHILD の親だけを辿る (持ち主とデスクトップは親と見ない)。どちらかが無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE。
//! - GetTopWindow は最初の子、無ければ最後のエラーを変えずに 0。
//! - EnumChildWindows は呼んだときの子孫を、親が先の深さ優先で Z 順に渡す。次に来るはずの子を呼び返しが壊せば飛ばす。子が無ければ
//!   最後のエラーを変えずに FALSE、終わりまで渡せば最後の呼び返しの答え、0 を返せばそこで止めて FALSE。
//! - 無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0。

#[cfg(kani)]
mod proofs;

use crate::end::End;
use crate::win::api::{Api, FALSE, TRUE, api, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::Reply;

use super::family::{self, Family};
use super::enumerate::Reach;
use super::{Hwnd, desktop};

/// 木を辿る関数。
pub static APIS: [Api; 4] = [
    api!(User32, "GetAncestor", get_ancestor),
    api!(User32, "IsChild", is_child),
    api!(User32, "GetTopWindow", get_top_window),
    api!(User32, "EnumChildWindows", enum_child_windows),
];

/// GetAncestor の番号の指す先祖。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Ancestor {
    /// GA_PARENT。
    Parent,
    /// GA_ROOT。
    Root,
    /// GA_ROOTOWNER。
    RootOwner,
}

/// GetAncestor の番号 `flags` の指す先祖。
///
/// # 契約
/// - 拒む: 1 から 3 の他の番号は `None`
/// - 後: 1 は GA_PARENT、2 は GA_ROOT、3 は GA_ROOTOWNER @kani(user_ancestor_step)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<Ancestor>)]
const fn ancestor(flags: u32) -> Option<Ancestor> {
    match flags {
        1 => Some(Ancestor::Parent),
        2 => Some(Ancestor::Root),
        3 => Some(Ancestor::RootOwner),
        _ => None,
    }
}

/// 先祖 `wanted` へ、様式 `style` で家族の位置が `family` のウィンドウから一つ上がった先。
///
/// # 契約
/// - 拒む: 上がらない (そのウィンドウが答え) なら `None`
/// - 後: 子は親。GA_ROOTOWNER なら WS_POPUP の持ち主へも上がる @kani(user_ancestor_step)
///
/// 篩型で絞らない: 番号と様式はどの値でも (写すだけ)
#[flux_rs::spec(fn(Ancestor, Family, u32) -> Option<Hwnd>)]
const fn above(wanted: Ancestor, family: Family, style: u32) -> Option<Hwnd> {
    match family {
        Family::Child { parent, .. } => Some(parent),
        Family::Owned { .. } | Family::Top => match (wanted, family::parent_answer(family, style)) {
            (Ancestor::RootOwner, owner) if owner != 0 => Some(Hwnd(owner)),
            _ => None,
        },
    }
}

/// `hwnd` から [`above`] を辿った一番上 (GA_ROOT か GA_ROOTOWNER の答え)。
///
/// # 契約
/// - 後: 上がる先の無い最初のウィンドウ @test(sake::guests wintree::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd, Ancestor) -> Hwnd)]
fn climbed(user: &User, hwnd: Hwnd, wanted: Ancestor) -> Hwnd {
    let mut at = hwnd;
    while let Some(up) = user.windows.get(&at).and_then(|window| above(wanted, window.family, window.style)) {
        at = up;
    }
    at
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 番号の指す先祖。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE、範囲の外の番号は ERROR_INVALID_PARAMETER で 0 @test(sake::guests wintree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn get_ancestor(ctx: &mut Ctx<'_, '_, User>, (hwnd, flags): (u32, u32)) -> Result<Reply, End> {
    let family = if hwnd == desktop::DESKTOP {
        None
    } else {
        match super::api::window_or_fail(ctx, hwnd, 0)? {
            Ok(window) => Some(window.family),
            Err(reply) => return Ok(reply),
        }
    };
    let Some(wanted) = ancestor(flags) else {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    };
    Ok(Reply::Return(match (family, wanted) {
        (None, _) => 0,
        (Some(Family::Child { parent, .. }), Ancestor::Parent) => parent.0,
        (Some(Family::Owned { .. } | Family::Top), Ancestor::Parent) => desktop::DESKTOP,
        (Some(_), Ancestor::Root | Ancestor::RootOwner) => climbed(ctx.dll(), Hwnd(hwnd), wanted).0,
    }))
}

/// IsChild で、家族の位置が `family` のウィンドウから親へ一つ上がった先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Climb {
    /// 探す親に着いた。
    Arrived,
    /// 着いていない親。
    Up(Hwnd),
    /// 子でないので、もう上がらない (持ち主へは上がらない)。
    Ended,
}

/// 親 `parent` を探して、家族の位置が `family` のウィンドウから一つ上がる。
///
/// # 契約
/// - 後: 子なら、その親が `parent` かどうか。子でなければ [`Climb::Ended`] @kani(user_child_climb)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Family, u32) -> Climb)]
const fn climb(family: Family, parent: u32) -> Climb {
    match family {
        Family::Child { parent: up, .. } => {
            if up.0 == parent {
                Climb::Arrived
            } else {
                Climb::Up(up)
            }
        }
        Family::Owned { .. } | Family::Top => Climb::Ended,
    }
}

/// Z 順の上からの子の並び `children` の最初のハンドル。
///
/// # 契約
/// - 後: 一番上の子、無ければ 0 @kani(user_top_child)
///
/// 篩型で絞らない: 並びはどの長さでも (最初を読むだけ)
#[flux_rs::spec(fn(&[Hwnd]) -> u32)]
fn top_child(children: &[Hwnd]) -> u32 {
    children.first().map_or(0, |child| child.0)
}

/// EnumChildWindows の親 `parent` が最上位のウィンドウの列挙になるなら、その範囲。
///
/// # 契約
/// - 拒む: NULL とデスクトップの他 (そのウィンドウの子孫の列挙) は `None`
/// - 後: NULL は最上位のウィンドウだけ、デスクトップはその子孫も @kani(user_child_enum_reach)
///
/// 篩型で絞らない: 番号はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<Reach>)]
const fn top_reach(parent: u32) -> Option<Reach> {
    match parent {
        0 => Some(Reach::Tops),
        desktop::DESKTOP => Some(Reach::Descendants),
        _ => None,
    }
}

/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: `hwnd` の WS_CHILD の親を辿って `parent` に着けば TRUE、着かなければ FALSE。どちらかが無いウィンドウなら ERROR_INVALID_WINDOW_HANDLE で FALSE @test(sake::guests wintree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32)) -> Result<Reply, End>)]
fn is_child(ctx: &mut Ctx<'_, '_, User>, (parent, hwnd): (u32, u32)) -> Result<Reply, End> {
    for asked in [parent, hwnd] {
        if asked != desktop::DESKTOP
            && let Err(reply) = super::api::window_or_fail(ctx, asked, FALSE)?
        {
            return Ok(reply);
        }
    }
    let user = ctx.dll();
    let mut at = Hwnd(hwnd);
    while let Some(window) = user.windows.get(&at) {
        match climb(window.family, parent) {
            Climb::Arrived => return Ok(Reply::Return(TRUE)),
            Climb::Up(up) => at = up,
            Climb::Ended => break,
        }
    }
    Ok(Reply::Return(FALSE))
}

/// # 契約
/// - 拒む: NULL とデスクトップ (他のアプリのウィンドウも並ぶ最上位の Z 順) は `Unsupported`
/// - 後: 最初の子 (無ければ 0)。無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で 0 @test(sake::guests wintree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32,)) -> Result<Reply, End>)]
fn get_top_window(ctx: &mut Ctx<'_, '_, User>, (hwnd,): (u32,)) -> Result<Reply, End> {
    if hwnd == 0 || hwnd == desktop::DESKTOP {
        return Err(unsupported("GetTopWindow", User32Case::TopLevelSibling));
    }
    match super::api::window_or_fail(ctx, hwnd, 0)? {
        Ok(window) => Ok(Reply::Return(top_child(&window.children))),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: NULL とデスクトップは [`super::enumerate::every`] の拒むもの
/// - 後: 子孫を親が先の深さ優先で呼び返しへ渡す列挙を始める。子が無ければ FALSE、無いウィンドウは ERROR_INVALID_WINDOW_HANDLE で FALSE。NULL は最上位のウィンドウだけ、デスクトップは最上位のウィンドウとその子孫 @test(sake::guests wintree::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列挙を積んだ後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (u32, u32, u32)) -> Result<Reply, End>)]
fn enum_child_windows(ctx: &mut Ctx<'_, '_, User>, (parent, proc_addr, data): (u32, u32, u32)) -> Result<Reply, End> {
    if let Some(reach) = top_reach(parent) {
        return super::enumerate::every(ctx, "EnumChildWindows", (proc_addr, data), reach);
    }
    if let Err(reply) = super::api::window_or_fail(ctx, parent, FALSE)? {
        return Ok(reply);
    }
    let mut rest = family::descendants(ctx.dll(), Hwnd(parent));
    rest.reverse();
    Ok(super::enumerate::begin(ctx, (proc_addr, data), rest, FALSE))
}
