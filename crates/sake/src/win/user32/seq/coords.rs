//! 列の WM_NCCALCSIZE と WINDOWPOS の座標。

use crate::end::End;
use crate::win::state;
use crate::win::user32::{Family, Hwnd, Rect, User, rects};

/// 座標を移す向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Toward {
    /// 画面の座標から、親のクライアントの座標へ。
    Parent,
    /// 親のクライアントの座標から、画面の座標へ。
    Screen,
}

/// 家族の位置 `family` のウィンドウの WM_NCCALCSIZE (wParam 1) と WINDOWPOS の座標の原点: 子は親のクライアントの左上、他は画面の左上
/// (Windows 実機 guest/richview.golden)。
///
/// # 契約
/// - 拒む: 子の親が無ければ内部の不変条件の違反
/// - 後: 上の点 @test(sake::guests richview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Family) -> Result<(i32, i32), End>)]
pub(super) fn origin(user: &User, family: Family) -> Result<(i32, i32), End> {
    match family {
        Family::Child { parent, .. } => {
            let client = user.window(parent.0).ok_or(state("子の親が無い"))?.client;
            Ok((client.left, client.top))
        }
        Family::Top | Family::Owned { .. } => Ok((0, 0)),
    }
}

/// 原点 `origin` の座標と画面の座標の間で移した長方形。
///
/// # 契約
/// - 後: 四辺から原点を引く (`Parent`) か足す (`Screen`、32 ビットで回る) @test(sake::guests richview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 座標はどの値でも (足すだけ)
#[flux_rs::spec(fn(Rect, (i32, i32), Toward) -> Rect)]
pub(super) const fn shifted(rect: Rect, (left, top): (i32, i32), toward: Toward) -> Rect {
    let (dx, dy) = match toward {
        Toward::Parent => (left.wrapping_neg(), top.wrapping_neg()),
        Toward::Screen => (left, top),
    };
    let [left, top, right, bottom] = rects::offset([rect.left, rect.top, rect.right, rect.bottom], dx, dy);
    Rect { left, top, right, bottom }
}

/// ウィンドウ `hwnd` の長方形の、WINDOWPOS の座標。
///
/// # 契約
/// - 拒む: ウィンドウか子の親が無ければ内部の不変条件の違反
/// - 後: [`origin`] からの長方形 @test(sake::guests richview::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Rect, End>)]
pub(super) fn own_rect(user: &User, hwnd: Hwnd) -> Result<Rect, End> {
    let window = user.window(hwnd.0).ok_or(state("ウィンドウが無い"))?;
    Ok(shifted(window.window, origin(user, window.family)?, Toward::Parent))
}

/// 長方形の WINDOWPOS の位置と大きさ (x、y、cx、cy)。
///
/// # 契約
/// - 後: 左上と幅と高さ (飽和する) @test(the_sdlwindow_scenario_translated_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
#[flux_rs::spec(fn(Rect) -> [i32; 4])]
pub const fn position(rect: Rect) -> [i32; 4] {
    [rect.left, rect.top, rect.right.saturating_sub(rect.left), rect.bottom.saturating_sub(rect.top)]
}
