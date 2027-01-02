//! ウィザード形式のシート (PSH_WIZARD) の置き場と、戻る・次へ・完了のボタンの状態 (画素とシートのクライアント座標)。
//!
//! Windows 実機 (guest/sheetwizard.golden、en-US、"MS Shell Dlg" 8) で測った決まり: 枠のひな形は 290x46 (ダイアログの単位) で、
//! クライアントはページより横に 21、縦に 70 大きい。ボタンはひな形の場所から増えた分だけ動き、ヘルプを出さなければさらに右へ寄る。

use sake_geom::Size;
use super::layout::{Act, Area, BUTTON, Move, Target};

/// 戻るのボタンの番号。
pub const BACK_ID: u32 = 12323;
/// 次へのボタンの番号。
pub const NEXT_ID: u32 = 12324;
/// 完了のボタンの番号。
pub const FINISH_ID: u32 = 12325;
/// ページと下のボタンの間の線の番号。
const LINE_ID: u32 = 12326;
/// 見出しの下の線の番号 (出さない)。
const HEADER_LINE_ID: u32 = 12327;
/// ページの大きさの下限 (276 x 120 ダイアログの単位)。
pub const SMALLEST_PAGE: Size<i32> = Size { width: 414, height: 195 };

/// ひな形の始めのクライアントがページより大きい分。
const MARGIN: Size<i32> = Size { width: 21, height: 70 };
/// ひな形の Cancel とヘルプのボタンの左端。
const CANCEL_X: i32 = 264;
const HELP_X: i32 = 350;
/// 次へのボタンの左端から Cancel のボタンの左端まで。
const TO_CANCEL: i32 = 85;

/// `template` の大きさのページを置くシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wizard {
    /// クライアントの大きさ。
    pub client: Size<i32>,
    /// ページ。
    pub page: Area,
    /// 見えないタブのコントロール。大きいページでも広げない。
    pub tab: Area,
    /// ページと下のボタンの間の線。
    pub line: Area,
    /// 下のボタンの上端。
    pub buttons_y: i32,
    /// 戻る・次へ・Cancel・ヘルプのボタンの左端。完了は次へと同じ場所。
    pub buttons_x: [i32; 4],
}

/// ページのひな形の大きさ `template` のウィザードの置き場。`help` はヘルプのボタンを出すか。
///
/// # 契約
/// - 後: ページは下限まで広げた大きさ、クライアントはそれより (21, 70) 大きく、ボタンは左から戻る・次へ・Cancel・ヘルプ
///   (@test(sake_comctl32_core::sheet::wizard::tests::the_buttons_keep_their_order) @test(sake::guests sheetwizard::the_default_host_matches_windows))
#[must_use]
pub fn layout(template: Size<i32>, help: bool) -> Wizard {
    let size = Size { width: template.width.max(SMALLEST_PAGE.width), height: template.height.max(SMALLEST_PAGE.height) };
    let hidden = if help { 0 } else { HELP_X.saturating_sub(CANCEL_X) };
    let shift = size.width.saturating_sub(SMALLEST_PAGE.width).saturating_add(hidden);
    let cancel = CANCEL_X.saturating_add(shift);
    let next = cancel.saturating_sub(TO_CANCEL);
    Wizard {
        client: Size { width: size.width.saturating_add(MARGIN.width), height: size.height.saturating_add(MARGIN.height) },
        page: Area { x: 11, y: 11, size },
        tab: Area { x: 11, y: 11, size: Size { width: SMALLEST_PAGE.width, height: 5 } },
        line: Area { x: 11, y: size.height.saturating_add(23), size: Size { width: size.width, height: 2 } },
        buttons_y: size.height.saturating_add(37),
        buttons_x: [next.saturating_sub(BUTTON.width), next, cancel, HELP_X.saturating_add(shift)],
    }
}

/// ページに合わせてウィザードのシートを置き直す順。`window` はシートの新しいウィンドウの大きさ。
///
/// # 契約
/// - 後: シート、タブ、線、ボタン、ページの順。完了と出さないヘルプと見出しの下の線は隠す
///   (@test(sake_comctl32_core::sheet::wizard::tests::the_page_is_placed_last) @test(sake::guests sheetwizard::the_default_host_matches_windows))
#[must_use]
pub fn moves(wizard: &Wizard, window: Size<i32>, help: bool) -> Vec<Move> {
    let put = |target, area| Move { target, act: Act::Put(area) };
    let button = |x| Area { x, y: wizard.buttons_y, size: BUTTON };
    let [back, next, cancel, help_at] = wizard.buttons_x;
    let mut out = vec![
        put(Target::Sheet, Area { x: 0, y: 0, size: window }),
        put(Target::Item(super::template::TAB_ID), wizard.tab),
        put(Target::Item(LINE_ID), wizard.line),
        put(Target::Item(BACK_ID), button(back)),
        put(Target::Item(NEXT_ID), button(next)),
        put(Target::Item(FINISH_ID), button(next)),
        Move { target: Target::Item(FINISH_ID), act: Act::Hide },
        put(Target::Item(2), button(cancel)),
        put(Target::Item(9), button(help_at)),
    ];
    if !help {
        out.push(Move { target: Target::Item(9), act: Act::Hide });
    }
    out.push(Move { target: Target::Item(HEADER_LINE_ID), act: Act::Hide });
    out.push(Move { target: Target::Page, act: Act::Raise(wizard.page) });
    out
}

/// PSWIZB_BACK。
const BACK: u32 = 1;
/// PSWIZB_NEXT。
const NEXT: u32 = 2;
/// PSWIZB_FINISH。
const FINISH: u32 = 4;
/// PSWIZB_DISABLEDFINISH。
const DISABLED_FINISH: u32 = 8;

/// PSM_SETWIZBUTTONS の後のボタンの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buttons {
    /// 戻る・次へのボタンが使えるか。
    pub enabled: [bool; 2],
    /// 完了のボタンが使えるか。完了の旗がどちらも無ければ前のままにする。
    pub finish: Option<bool>,
    /// 次への代わりに完了のボタンを出すか。
    pub finishing: bool,
    /// 既定にして焦点を置くボタンの番号。
    pub chosen: u32,
}

/// PSM_SETWIZBUTTONS の旗 `flags` のボタンの状態。
///
/// # 契約
/// - 拒む: 4 つの旗の外の旗は `None`
/// - 後: 戻ると次へは旗のとおり、完了は旗があれば PSWIZB_FINISH の時だけ使え、既定は完了・次へ・戻る・Cancel の順で使えるもの
///   (@test(sake_comctl32_core::sheet::wizard::tests::the_chosen_button_is_enabled) @test(sake::guests sheetwizard::the_default_host_matches_windows))
#[must_use]
pub const fn buttons(flags: u32) -> Option<Buttons> {
    if flags & !(BACK | NEXT | FINISH | DISABLED_FINISH) != 0 {
        return None;
    }
    let back = flags & BACK != 0;
    let next = flags & NEXT != 0;
    let finishing = flags & (FINISH | DISABLED_FINISH) != 0;
    let finish = if finishing { Some(flags & FINISH != 0) } else { None };
    let chosen = if flags & FINISH != 0 {
        FINISH_ID
    } else if next && !finishing {
        NEXT_ID
    } else if back {
        BACK_ID
    } else {
        2
    };
    Some(Buttons { enabled: [back, next], finish, finishing, chosen })
}

#[cfg(test)]
mod tests;
