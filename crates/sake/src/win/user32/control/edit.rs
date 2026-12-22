//! Edit の文字の選択と、文字を替えたときの知らせ。
//!
//! Windows 実機 (guest/dlgfocus.golden):
//! - EM_SETSEL は 1 を返す。始めが -1 なら前の選択の終わりに揃えて解き、他は文字の長さに収めて小さい方を始めにする (負の値も長さより
//!   大きい値と同じ)。最後のエラーは、フォーカスのある Edit では 0、無い Edit では ERROR_ACCESS_DENIED になる。
//! - EM_GETSEL は始めと終わりを下位と上位の語に持つ値を返し、渡した番地へ始めと終わりを書く。
//! - WM_SETTEXT は選択を解き、空でない文字なら最後のエラーを 0 にして、親へ EN_UPDATE と EN_CHANGE を送る。コンボボックスの中の Edit は知らせない。

use crate::end::End;
use crate::guest::Va;
use crate::win::abi::{self, Guest};
use crate::win::api::{TRUE, unsupported};
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::user32::User;
use crate::win::user32::seq::{self, Done, Effect, Step};
use crate::win::user32::{Hwnd, Role};
use crate::win::{Reply, state};

use super::focus::{EM_GETPASSWORDCHAR, EM_SETSEL, notice};
use super::{Control, Kind};

/// EM_GETSEL。
pub(in crate::win::user32) const EM_GETSEL: u32 = 0x00B0;
/// ES_PASSWORD。
const ES_PASSWORD: u32 = 0x0020;
/// EN_CHANGE。
const EN_CHANGE: u32 = 0x0300;
/// EN_UPDATE。
const EN_UPDATE: u32 = 0x0400;
/// 関数の名前 (扱わない使い方の報告)。
const API: &str = "ControlProc";

/// 選んだ文字の範囲 (始めは終わり以下)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    /// 始め。
    from: u32,
    /// 終わり。
    to: u32,
}

impl Selection {
    /// 長さ `len` の文字で EM_SETSEL (`from`, `to`) をした後の選択。
    ///
    /// # 契約
    /// - 後: モジュールの説明の範囲で、始め ≦ 終わり @kani(user_edit_selection) @test(sake::guests dlgfocus::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数はどの値でも (長さに収める)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32, u32, u32) -> Self)]
    pub const fn chosen(self, from: u32, to: u32, len: u32) -> Selection {
        if from == u32::MAX {
            return Selection { from: self.to, to: self.to };
        }
        let from = if from < len { from } else { len };
        let to = if to < len { to } else { len };
        if from <= to { Selection { from, to } } else { Selection { from: to, to: from } }
    }

    /// 範囲の両端。
    ///
    /// # 契約
    /// - 後: 始めと終わり @kani(user_edit_selection)
    ///
    /// 篩型で絞らない: 位置はどの値でも (写すだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> (u32, u32))]
    pub const fn ends(self) -> (u32, u32) {
        (self.from, self.to)
    }
}

/// Edit `hwnd` の選択を替える。
///
/// # 契約
/// - 拒む: Edit でなければ内部の不変条件の違反
/// - 後: 選択が `new` @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 変える: user.windows
/// - 失敗: 変えうる user.windows — 書き換えられる形で借りる。どのウィンドウも変えない
fn select(user: &mut User, hwnd: Hwnd, new: Selection) -> Result<(), End> {
    let Some(Role::Control(Control { kind: Kind::Edit { selection, .. }, .. })) = user.windows.get_mut(&hwnd).map(|window| &mut window.role) else {
        return Err(state("選択を持つ Edit が無い"));
    };
    *selection = new;
    Ok(())
}

/// Edit `edit` の WM_SETTEXT で文字を `text` に替える。`in_combo` はコンボボックスの中の Edit か。
///
/// # 契約
/// - 拒む: Edit でなければ内部の不変条件の違反
/// - 後: 文字を替えて選択を解き、空でない文字なら最後のエラーを 0 にし、コンボボックスの外なら親へ EN_UPDATE と EN_CHANGE を送って TRUE @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 知らせを送る途中で止まる
///
/// 篩型で絞らない: 文字の長さはどれでも (持つだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Vec<u8>, bool) -> Result<Reply, End>)]
pub(super) fn set_text(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, text: Vec<u8>, in_combo: bool) -> Result<Reply, End> {
    let empty = text.is_empty();
    select(ctx.dll_mut(), edit, Selection::default())?;
    ctx.dll_mut().windows.get_mut(&edit).ok_or(state("文字を持つ Edit が無い"))?.text = text;
    // 見える Edit は後で描き直す (キャレットは描き直すと点く)。
    let mut steps = if crate::win::user32::family::shown(ctx.dll(), edit) { vec![Step::Effect(Effect::Invalidate(edit))] } else { Vec::new() };
    if !empty {
        steps.push(Step::Succeed);
    }
    if !in_combo {
        steps.push(notice(ctx.dll(), edit, EN_UPDATE)?);
        steps.push(notice(ctx.dll(), edit, EN_CHANGE)?);
    }
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// Edit `edit` の選択と伏せ字のメッセージ。
///
/// # 契約
/// - 拒む: Edit でなければ内部の不変条件の違反、見える Edit の選択を替えるなら `VisibleControlRepaint`、ASCII でない文字の途中の位置、
///   伏せ字の Edit、他のメッセージなら `UnmeasuredControlMessage`
/// - 後: モジュールの説明の答え。EM_GETPASSWORDCHAR は 0 @test(sake::guests dlgfocus::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 選択の片方を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, u32, u32, u32) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, edit: Hwnd, message: u32, wparam: u32, lparam: u32) -> Result<Reply, End> {
    let (window, control) = super::repaint::control(ctx.dll(), edit)?;
    let Kind::Edit { selection, .. } = control.kind else {
        return Err(state("選択を持つ Edit が無い"));
    };
    let unmeasured = || unsupported(API, User32Case::UnmeasuredControlMessage);
    let len = u32::try_from(window.text.len()).map_err(|_| state("Edit の文字の長さが 32 ビットを超えた"))?;
    // 二バイトの文字の途中を指せる位置は、文字の両端だけにする。
    let placed = |selection: Selection| window.text.is_ascii() || [selection.from, selection.to].iter().all(|end| *end == 0 || *end == len);
    match message {
        EM_SETSEL => {
            let new = selection.chosen(wparam, lparam, len);
            if !placed(new) {
                return Err(unmeasured());
            }
            let shown = crate::win::user32::family::shown(ctx.dll(), edit);
            let thread = ctx.at().thread;
            let focused = ctx.dll().queues.get(&thread).and_then(|queue| queue.focus.hwnd()) == Some(edit);
            // 見える Edit では、フォーカスを失った後に選択を解くときだけを測った (Windows 実機 guest/dlgstart.golden)。
            if shown && (focused || new.from != new.to) {
                return Err(unsupported(API, User32Case::VisibleControlRepaint));
            }
            select(ctx.dll_mut(), edit, new)?;
            ctx.set_last_error(if focused { WinError::SUCCESS } else { WinError::ACCESS_DENIED })?;
            let steps = if shown { super::repaint::line_steps(ctx.dll(), edit)? } else { Vec::new() };
            seq::run(ctx, thread, steps, Done::Value(TRUE))
        }
        EM_GETSEL => {
            let (from, to) = selection.ends();
            let answer = to.checked_shl(16).filter(|_| to <= 0xFFFF).ok_or_else(unmeasured)? | from;
            if !window.text.is_ascii() && to != 0 {
                return Err(unmeasured());
            }
            let at = ctx.at();
            for (addr, value) in [(wparam, from), (lparam, to)] {
                if addr != 0 && let Err(reply) = abi::write_bytes(ctx.core().process, ctx.env(), Va::new(addr), &value.to_le_bytes()).or_raise(at)? {
                    return Ok(reply);
                }
            }
            Ok(Reply::Return(answer))
        }
        EM_GETPASSWORDCHAR if window.style & ES_PASSWORD == 0 => Ok(Reply::Return(0)),
        _ => Err(unmeasured()),
    }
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
    /// ウィンドウ `hwnd` がスレッド `thread` の作った生きた Edit のコントロール (ComboBox の中の Edit を含む) か。
    ///
    /// # 契約
    /// - 拒む: 無いウィンドウ、他のスレッドのウィンドウ、作成か破棄の途中のウィンドウ、Edit でないウィンドウは偽
    /// - 後: `thread` が作った生きた Edit のコントロールなら真 @test(sake::guests comboedit::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn edit_control(&self, hwnd: Hwnd, thread: kome::ThreadId) -> bool {
        self.windows.get(&hwnd).is_some_and(|window| {
            window.thread == thread && window.life == crate::win::user32::Life::Alive && matches!(window.role, Role::Control(Control { kind: Kind::Edit { .. }, .. }))
        })
    }
}
