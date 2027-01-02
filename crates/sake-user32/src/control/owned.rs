//! ウィンドウの役のうち、コントロールの持つもの (フォントと状態) の読み書き。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::state;
use crate::cases::User32Case;
use crate::{Hwnd, Life, Role, User};
use super::{Control, Kind};

/// コントロールのフォントを覚える。
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<(), End>)]
pub(crate) fn set_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<(), End> {
    let control = ctx.dll_mut().control_mut(hwnd).ok_or(state("フォントを覚えるコントロールが無い"))?;
    control.font = font;
    // フォントを持たせると、余白はフォントから決まる値に戻る。
    control.margins = None;
    Ok(())
}

/// WM_SETFONT: 覚える種類はフォントを覚える (コンボボックスは中の Edit `owner` にも)。
///
/// # 契約
/// - 拒む: 見えるコントロールの描き直し (lparam が 0 でない) は `VisibleControlRepaint`
/// - 後: Edit は 1、他は 0 @test(sake::guests dialog::the_default_host_matches_windows)
pub(super) fn font_message(ctx: &mut Ctx<'_, '_, User>, (hwnd, owner): (Hwnd, Hwnd), kind: &Kind, (font, redraw): (u32, u32)) -> Result<Reply, End> {
    if redraw != 0 && ctx.dll().windows.shown(hwnd) {
        return Err(unsupported("ControlProc", User32Case::VisibleControlRepaint));
    }
    if kind.takes_font() {
        set_font(ctx, hwnd, font)?;
    }
    if matches!(kind, Kind::ComboBox { .. }) {
        set_font(ctx, owner, font)?;
    }
    Ok(Reply::Return(u32::from(matches!(kind, Kind::Edit { .. }))))
}

/// ウィンドウの役 `role` が文字を自分で持つ Edit の仲間 (Edit・ComboBox・RICHEDIT) か。
///
/// # 契約
/// - 拒む: 他の役なら偽
/// - 後: Edit・ComboBox・RICHEDIT のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
#[must_use]
pub(crate) const fn edits_text(role: &Role) -> bool {
    matches!(role, Role::Control(Control { kind: Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::RichEdit { .. }, .. }))
}

impl User {
    /// ウィンドウ `hwnd` のコントロールの変えられる状態。
    pub(crate) fn control_mut(&mut self, hwnd: Hwnd) -> Option<&mut Control> {
        match self.roles.of_mut(hwnd) {
            Some(Role::Control(control)) => Some(control),
            Some(Role::Guest | Role::Derived(_) | Role::Dialog(_) | Role::Screen) | None => None,
        }
    }

    /// ウィンドウ `hwnd` がスレッド `thread` の作った生きた Edit のコントロール (ComboBox の中の Edit を含む) か。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウ、他のスレッドのウィンドウ、作成か破棄の途中のウィンドウ、Edit でないウィンドウは偽
    /// - 後: `thread` が作った生きた Edit のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
    #[must_use]
    pub fn edit_control(&self, hwnd: Hwnd, thread: kome::ThreadId) -> bool {
        self.windows.get(&hwnd).is_some_and(|window| {
            window.thread == thread && window.life == Life::Alive && matches!(self.roles.of(hwnd), Role::Control(Control { kind: Kind::Edit { .. }, .. }))
        })
    }
}
