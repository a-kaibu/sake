//! ウィンドウの役のうち、コントロールの持つもの (フォントと状態) の読み書き。

use crate::end::End;
use crate::win::ctx::Ctx;
use crate::win::state;
use crate::win::user32::{Hwnd, Life, Role, User};
use super::{Control, Kind};

/// コントロールのフォントを覚える。
///
/// # 契約
/// - 拒む: コントロールでなければ内部の不変条件の違反
/// - 後: コントロールのフォントが `font`
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: フォントのハンドルはどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32) -> Result<(), End>)]
pub(super) fn set_font(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, font: u32) -> Result<(), End> {
    ctx.dll_mut().control_mut(hwnd).ok_or(state("フォントを覚えるコントロールが無い"))?.font = font;
    Ok(())
}

/// ウィンドウの役 `role` が文字を自分で持つ Edit の仲間 (Edit・ComboBox・RICHEDIT) か。
///
/// # 契約
/// - 拒む: 他の役なら偽
/// - 後: Edit・ComboBox・RICHEDIT のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
#[must_use]
pub(in crate::win::user32) const fn edits_text(role: &Role) -> bool {
    matches!(role, Role::Control(Control { kind: Kind::Edit { .. } | Kind::ComboBox { .. } | Kind::RichEdit { .. }, .. }))
}

impl User {
    /// ウィンドウ `hwnd` のコントロールの変えられる状態。
    ///
    /// # 契約
    /// - 拒む: コントロールでなければ `None`
    /// - 後: その状態
    /// - 変える: self.windows
    pub(in crate::win::user32) fn control_mut(&mut self, hwnd: Hwnd) -> Option<&mut Control> {
        match self.windows.get_mut(&hwnd).map(|window| &mut window.role) {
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
    pub(in crate::win) fn edit_control(&self, hwnd: Hwnd, thread: kome::ThreadId) -> bool {
        self.windows.get(&hwnd).is_some_and(|window| {
            window.thread == thread && window.life == Life::Alive && matches!(window.role, Role::Control(Control { kind: Kind::Edit { .. }, .. }))
        })
    }
}
