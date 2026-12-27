//! プロパティシートの保存する状態と、ページへの知らせの種類。

use sake_comctl32_core::sheet::layout;
use sake_save::Save;

use super::messages::*;

/// PROPSHEETHEADERA の、後で使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sheet {
    /// hInstance。
    #[save(1)]
    pub(super) instance: u32,
    /// pszCaption。
    #[save(2)]
    pub(super) caption: u32,
    /// pfnCallback。
    #[save(3)]
    pub(super) callback: u32,
    /// 始めのページの写しの番地。
    #[save(4, absent = 0)]
    pub(super) page: u32,
    /// phpage の配列の番地。
    #[save(5, absent = 0)]
    pub(super) list: u32,
    /// ページの数。
    #[save(6, absent = 1)]
    pub(super) pages: u32,
    /// PropertySheetW で開いたか。
    #[save(7, absent = false)]
    pub(super) wide: bool,
}

/// ページを作った後の、置き直すシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Frame {
    /// ヘッダーの欄。
    #[save(1)]
    pub(super) sheet: Sheet,
    /// シートのウィンドウ。
    #[save(2)]
    pub(super) hwnd: u32,
    /// ページのウィンドウ。
    #[save(3)]
    pub(super) page: u32,
    /// 長方形を受ける 32 バイトのブロック (二つ分)。
    #[save(4)]
    pub(super) scratch: u32,
    /// ページのウィンドウの大きさ。
    #[save(5)]
    pub(super) template: layout::Extent,
    /// シートの新しいウィンドウの大きさ。
    #[save(6)]
    pub(super) window: layout::Extent,
    /// シートの左上 (画面の座標)。
    #[save(7)]
    pub(super) left: i32,
    #[save(8)]
    pub(super) top: i32,
    /// ページを見せて焦点を置いた後にすること。
    #[save(9, absent = After::Opening)]
    pub(super) after: After,
}

/// ページを見せて焦点を置いた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// シートを開いた所。WM_INITDIALOG を終える。
    #[save(1)]
    Opening,
    /// 適用の後の見せ直し。ページへ知らせ (-211) を送る。
    #[save(2)]
    Applying {
        #[save(1)]
        closing: Closing,
    },
    /// ページの切り替えの見せ直し。前のページ (`closing.page`) を隠し、PSM_SETCURSEL に TRUE を答える。
    #[save(3)]
    Switching {
        #[save(1)]
        closing: Closing,
    },
}

/// シートの一つのページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Slot {
    /// ページの写しの番地。
    #[save(1)]
    pub(super) copy: u32,
    /// ページのウィンドウ。作る前は 0。
    #[save(2)]
    pub(super) window: u32,
}

/// 切り替えている途中のシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Switch {
    /// PSHNOTIFY と前のページ。
    #[save(1)]
    pub(super) closing: Closing,
    /// 切り替える先の番号。
    #[save(2)]
    pub(super) index: u32,
}

/// 開いているシート。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Open {
    /// 今のページのウィンドウ。
    #[save(1)]
    pub(super) page: u32,
    /// 開き終えたシートの置き場。開く途中は無い。
    #[save(2, absent = None)]
    pub(super) shown: Option<Frame>,
    /// 適用したことがあるか (PropertySheetA の答えが 1 になる)。
    #[save(3, absent = false)]
    pub(super) applied: bool,
    /// 全てのページ。
    #[save(4, absent = Vec::new())]
    pub(super) pages: Vec<Slot>,
    /// ページを切り替えている間か。この間の WM_ERASEBKGND は何も塗らずに 0 を答える。
    #[save(5, absent = false)]
    pub(super) switching: bool,
    /// 切り替えで隠し、次のシートの WM_PAINT で WM_NCPAINT を送るページ。無ければ 0。
    #[save(6, absent = 0)]
    pub(super) hidden: u32,
}

/// ページへ知らせを送っているシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Closing {
    /// シートのウィンドウ。
    #[save(1)]
    pub(super) hwnd: u32,
    /// 今のページのウィンドウ。
    #[save(2)]
    pub(super) page: u32,
    /// ページへ送る PSHNOTIFY。
    #[save(3)]
    pub(super) header: u32,
}

/// 閉じるシートが今のページへ送る知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Notice {
    KillActive,
    Apply,
    ApplyNow,
    Applied,
    QueryCancel,
    Reset,
}

impl Notice {
    /// NMHDR の code。
    pub(super) const fn code(self) -> u32 {
        match self {
            Notice::KillActive => PSN_KILLACTIVE,
            Notice::Apply | Notice::ApplyNow => PSN_APPLY,
            Notice::Applied => PSN_APPLIED,
            Notice::QueryCancel => PSN_QUERYCANCEL,
            Notice::Reset => PSN_RESET,
        }
    }

    /// PSHNOTIFY の lParam。OK の適用と適用の後の知らせだけが 1 (guest/sheetone.golden・guest/sheetapply.golden)。
    pub(super) const fn lparam(self) -> u32 {
        match self {
            Notice::Apply | Notice::Applied => 1,
            Notice::KillActive | Notice::ApplyNow | Notice::QueryCancel | Notice::Reset => 0,
        }
    }
}
