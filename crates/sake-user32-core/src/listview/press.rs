//! ボタンを押すメッセージの読み方と、親への知らせの番号 (Windows 実機 guest/listmouse.golden と listdrag.golden)。

use crate::cases::User32Case;

mod clicked;

#[cfg(test)]
mod tests;

pub use clicked::{Spot, clicked};

const WM_LBUTTONDBLCLK: u32 = 0x0203;
const WM_RBUTTONDOWN: u32 = 0x0204;
const WM_RBUTTONDBLCLK: u32 = 0x0206;

const NM_CLICK: u32 = 0xFFFF_FFFE;
const NM_DBLCLK: u32 = 0xFFFF_FFFD;
const NM_RCLICK: u32 = 0xFFFF_FFFB;
const NM_RDBLCLK: u32 = 0xFFFF_FFFA;
const LVN_BEGINDRAG: u32 = 0xFFFF_FF93;
const LVN_BEGINRDRAG: u32 = 0xFFFF_FF91;

/// ボタンを押すメッセージのボタンと回数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pushed {
    /// 右のボタンか。
    pub right: bool,
    /// ダブルクリックか。
    pub double: bool,
}

/// `message` のボタンと回数。
///
/// # 契約
/// - 後: 右は WM_RBUTTONDOWN と WM_RBUTTONDBLCLK、二回は二つの DBLCLK @test(the_message_names_the_button_and_the_count)
#[must_use]
pub const fn pushed(message: u32) -> Pushed {
    Pushed { right: matches!(message, WM_RBUTTONDOWN | WM_RBUTTONDBLCLK), double: matches!(message, WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK) }
}

/// ボタンを受ける一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct List {
    /// ラベルを編集できるか。
    pub edit_labels: bool,
    /// 前に押したボタンが離れるのを待つか。
    pub waiting: bool,
}

/// 一覧がボタンを受けられるか。ラベルを編集できる一覧の押し方は編集の始まりの測定が要り、離れるのを待つ間の次の押下も同じ。
///
/// # 契約
/// - 拒む: ラベルを編集できる一覧は `UnmeasuredControlStyle`、待つ一覧は `UnmeasuredControlMessage` @test(only_an_idle_list_without_label_edit_takes_a_press)
pub const fn pressable(List { edit_labels, waiting }: List) -> Result<(), User32Case> {
    if edit_labels {
        return Err(User32Case::UnmeasuredControlStyle);
    }
    if waiting {
        return Err(User32Case::UnmeasuredControlMessage);
    }
    Ok(())
}

/// 親に送る知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Notices {
    /// クリックの知らせの番号。
    pub click: u32,
    /// 答えが 0 なら WM_CONTEXTMENU を送るか。
    pub menu: bool,
    /// 続けて LVN_ITEMACTIVATE を送るか。
    pub activate: bool,
}

/// 押し方 `pushed` の知らせ。
///
/// # 契約
/// - 後: 番号は NM_CLICK・NM_DBLCLK・NM_RCLICK・NM_RDBLCLK。一回の右は menu、項目の上の左の二回は activate @test(a_click_tells_its_own_code)
#[must_use]
pub const fn notices(Pushed { right, double }: Pushed, on_item: bool) -> Notices {
    let click = match (right, double) {
        (false, false) => NM_CLICK,
        (false, true) => NM_DBLCLK,
        (true, false) => NM_RCLICK,
        (true, true) => NM_RDBLCLK,
    };
    Notices { click, menu: right && !double, activate: double && !right && on_item }
}

/// ドラッグの始まりの知らせの番号。
///
/// # 契約
/// - 後: 左は LVN_BEGINDRAG、右は LVN_BEGINRDRAG @test(a_click_tells_its_own_code)
#[must_use]
pub const fn drag_code(right: bool) -> u32 {
    if right { LVN_BEGINRDRAG } else { LVN_BEGINDRAG }
}
