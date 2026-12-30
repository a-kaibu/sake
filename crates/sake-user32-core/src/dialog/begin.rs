//! 作ったダイアログの置き場と、WM_INITDIALOG の送り方とその後の分かれ (Windows 実機 guest/dialog.golden・dlgplace.golden・dlgmodeless.golden・
//! dlgtemplatechild.golden)。

#[cfg(test)]
mod tests;

use sake_geom::{Point, Rect, Size};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::Hwnd;

use crate::cases::User32Case;
use crate::dialog::centered;
use crate::dialog::end::Session;
use crate::dialog::proc::first_tab_stop;
use crate::dialog::state::Mode;
use crate::dialog::window::{DS_ABSALIGN, DS_CENTER};
use crate::insets::fits;
use crate::placing::Placing;
use crate::restyle::WS_CHILD;

/// ダイアログを置くのに要るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spot {
    /// テンプレートの様式。
    pub style: u32,
    /// 持ち主のクライアントの左上 (持ち主が無ければ `None`)。
    pub owner: Option<Point<i32>>,
    /// テンプレートの位置 (ダイアログの単位)。
    pub units: Point<i32>,
    /// ダイアログの基準の単位。
    pub base: Size<i32>,
    /// 窓の外側の大きさ。
    pub outer: Size<i32>,
    /// 作業の領域。
    pub work: Rect<i32>,
}

/// 窓の左上。DS_CENTER は作業の領域の真ん中、他は持ち主のクライアント (持ち主が無いか DS_ABSALIGN なら画面) の左上から置く。
///
/// # 契約
/// - 拒む: 作業の領域より大きければ `DialogLargerThanWorkArea`
/// - 後: 上の置き場 @test(a_centered_box_leaves_even_margins) @test(an_absolute_box_ignores_the_owner)
pub fn position(spot: Spot) -> Result<Point<i32>, User32Case> {
    let Spot { style, owner, units, base, outer, work } = spot;
    let larger = User32Case::DialogLargerThanWorkArea;
    if !fits(outer, work) {
        return Err(larger);
    }
    if style & DS_CENTER != 0 {
        let x = centered(work.left..work.right, outer.width).ok_or(larger)?;
        let y = centered(work.top..work.bottom, outer.height).ok_or(larger)?;
        return Ok(Point { x, y });
    }
    let origin = match owner {
        Some(owner) if style & DS_ABSALIGN == 0 => owner,
        Some(_) | None => Point { x: 0, y: 0 },
    };
    Placing { origin, units, base, outer, work }.corner().ok_or(larger)
}

/// WM_INITDIALOG の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Initial {
    /// 最初の WS_TABSTOP の子 (子のダイアログは 0)。
    pub wparam: u32,
    /// 作る関数へ渡した引数。
    pub lparam: u32,
}

/// 子を全て作ったダイアログ `hwnd` (テンプレートの様式 `style`) の WM_INITDIALOG の引数。
///
/// # 契約
/// - 拒む: 子のダイアログでないのに WS_TABSTOP の子が無ければ `DialogWithoutTabStop`
/// - 後: 子のダイアログ (DS_CONTROL) はフォーカスの行き先を持たず wParam は 0 @test(the_first_tab_stop_is_passed) @test(a_child_dialog_passes_no_focus)
pub fn initial(session: &impl Session, hwnd: Hwnd, style: u32) -> Result<Initial, User32Case> {
    let wparam = if style & WS_CHILD == 0 {
        first_tab_stop(session.windows(), hwnd).ok_or(User32Case::DialogWithoutTabStop)?.0
    } else {
        0
    };
    let lparam = session.modal(hwnd).map(|modal| modal.param).absent(Absent::NotFound, 0);
    Ok(Initial { wparam, lparam })
}

/// WM_INITDIALOG の戻った後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AfterInit {
    /// 子のダイアログ: 見えるテンプレートなら見せる。
    Child,
    /// モードレス: `asked` なら WM_INITDIALOG の答えがフォーカスを移すことを求めた。
    Modeless {
        /// フォーカスを移すか。
        asked: bool,
    },
    /// モーダル: 見せて輪に入る。
    Show,
    /// モーダルで EndDialog が済んでいる: WM_CHANGEUISTATE を送ってから壊す。
    Ended,
}

/// WM_INITDIALOG の答え `result` を受けた後。モーダルの 0 でない答えは、見せるときのフォーカスの行き先に最初の WS_TABSTOP の子を覚える
/// (モードレスは活性にしてすぐ移すので覚えない。覚えの無いダイアログは活性になってもフォーカスを当てない)。
///
/// # 契約
/// - 拒む: ダイアログでなければ `DialogDestroyedWhileCreating`
/// - 後: 上の覚えと、次にすること @test(a_modal_box_remembers_the_focus) @test(a_modeless_box_does_not_remember) @test(an_ended_box_only_changes_the_ui_state)
pub fn after_init(session: &mut impl Session, hwnd: Hwnd, result: u32) -> Result<AfterInit, User32Case> {
    let destroyed = User32Case::DialogDestroyedWhileCreating;
    let mode = session.modal(hwnd).ok_or(destroyed)?.mode;
    if result != 0 && mode == Mode::Modal {
        let focus = first_tab_stop(session.windows(), hwnd);
        session.modal_mut(hwnd).ok_or(destroyed)?.focus = focus;
    }
    if session.windows().get(&hwnd).is_some_and(|window| window.style & WS_CHILD != 0) {
        return Ok(AfterInit::Child);
    }
    let ended = session.modal(hwnd).ok_or(destroyed)?.ended.is_some();
    Ok(match (mode, ended) {
        (Mode::Modeless, ended) => AfterInit::Modeless { asked: result != 0 && !ended },
        (Mode::Modal, false) => AfterInit::Show,
        (Mode::Modal, true) => AfterInit::Ended,
    })
}
