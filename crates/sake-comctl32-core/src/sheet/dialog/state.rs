//! 開いているシートの保存する状態と、ページへの知らせの種類。

use sake_winapi::encoding::Encoding;
use sake_save::Save;

use super::messages::{PSN_APPLIED, PSN_HELP, PSN_APPLY, PSN_KILLACTIVE, PSN_QUERYCANCEL, PSN_RESET, PSN_WIZBACK, PSN_WIZFINISH, PSN_WIZNEXT, PSH_WIZARD};
use super::modeless::Held;
use crate::sheet::layout;

/// PROPSHEETHEADERA の、後で使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Sheet {
    /// hInstance。
    pub instance: u32,
    /// pszCaption。
    pub caption: u32,
    /// pfnCallback。
    pub callback: u32,
    /// 始めのページの写しの番地。
    pub page: u32,
    /// phpage の配列の番地。
    pub list: u32,
    /// ページの数。
    pub pages: u32,
    /// 始めのページの番号 (nStartPage)。
    pub start: u32,
    /// 全てのページのひな形の大きい方の cx と cy (ダイアログの単位の 4 バイト)。始めのページと同じなら 0。
    pub larger: u32,
    /// PropertySheetW で開いたか。
    pub encoding: Encoding,
    /// 適用のボタンを出すか (PSH_NOAPPLYNOW が無い)。
    pub apply: bool,
    /// PSH_PROPSHEETPAGE のページから作ったハンドルの配列のブロック。閉じる時に返す。無ければ 0。
    pub owned: u32,
    /// hwndParent。持ち主が無ければ 0。
    pub parent: u32,
    /// dwFlags。
    pub options: u32,
    /// ヘルプのボタンを出すか (PSH_HASHELP か PSP_HASHELP のページがある)。
    pub help: bool,
    /// ページのひな形の番地と大きさ (8 バイトずつ) を並べたブロック。閉じる時に返す。
    pub templates: u32,
    /// 資源のひな形のページがあるか。
    pub resources: bool,
    /// ヘッダーのアイコン (PSH_USEHICON のハンドルか PSH_USEICONID の番号や名前)。指定が無ければ 0。
    pub icon: u32,
    /// ページのアイコンを並べた画像の並び。無ければ 0。
    pub images: u32,
    /// 開く時に作れず除いた始めのページの番号。
    pub dropped: Option<u32>,
}

impl Sheet {
    /// ウィザード形式か。
    pub(super) const fn wizard(&self) -> bool {
        self.options & PSH_WIZARD != 0
    }

    /// 始めのページの、呼び出し側の並びでの番号。作れなかったページを除いた後は、残りの先頭 (除いた番号が 0 なら 1)。
    pub(super) const fn first(&self) -> u32 {
        match self.dropped {
            None => self.start,
            Some(0) => 1,
            Some(_) => 0,
        }
    }
}

/// ページを作った後の、置き直すシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Frame {
    /// ヘッダーの欄。
    pub sheet: Sheet,
    /// シートのウィンドウ。
    pub hwnd: u32,
    /// ページのウィンドウ。
    pub page: u32,
    /// 長方形を受ける 32 バイトのブロック (二つ分)。
    pub scratch: u32,
    /// ページのウィンドウの大きさ。
    pub template: layout::Extent,
    /// シートの新しいウィンドウの大きさ。
    pub window: layout::Extent,
    /// シートの左上 (画面の座標)。
    pub left: i32,
    /// 同上。
    pub top: i32,
    /// ページを見せて焦点を置いた後にすること。
    pub after: After,
}

/// ページを見せて焦点を置いた後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// シートを開いた所。WM_INITDIALOG を終える。
    Opening,
    /// 適用の後の見せ直し。ページへ知らせ (-211) を送る。
    Applying {
        /// 知らせを送るシート。
        closing: Closing,
    },
    /// ページの切り替えの見せ直し。前のページ (`closing.page`) を隠し、PSM_SETCURSEL に TRUE を答える。
    Switching {
        /// 知らせを送るシート。
        closing: Closing,
        /// 切り替えを頼んだもの。
        answer: Asked,
    },
}

/// ページの切り替えを頼んだもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asked {
    /// PSM_SETCURSEL。TRUE を答える。
    Selection,
    /// 無い番号の PSM_SETCURSEL。今のページを見せ直して 0 を答える (guest/sheetrefused.golden の tick 102)。
    Missing,
    /// ウィザードの戻る。0 を答える。
    Back,
    /// ウィザードの次へ。0 を答える。
    Next,
    /// PSM_REMOVEPAGE が今のページを消す。新しいページを見せた後に消したページを壊し、0 を答える。`handle` と `template` (写しでなければ 0) は消したページのもの。
    Removal {
        /// 消したページのハンドル。
        handle: u32,
        /// 返すひな形の写し。
        template: u32,
    },
}

/// シートの一つのページ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Slot {
    /// ページの写しの番地。
    pub copy: u32,
    /// ページのウィンドウ。作る前は 0。
    pub window: u32,
    /// ページのひな形の番地。
    pub template: u32,
    /// ひな形が資源の写しで、ページを解く時に返すか。
    pub copied: bool,
    /// PSM_CHANGED で変わったとされ、適用も PSM_UNCHANGED もされていないか。
    pub changed: bool,
    /// シートの中の置き場へ置いたか。前もって作ったページは、初めて見せる時に置く。
    pub placed: bool,
}

/// 切り替えている途中のシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Switch {
    /// PSHNOTIFY と前のページ。
    pub closing: Closing,
    /// 切り替える先の番号。
    pub index: u32,
    /// 切り替えを頼んだもの。
    pub answer: Asked,
}

/// 見せる先のページを用意している途中のシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Turn {
    /// シートのウィンドウ。
    pub hwnd: u32,
    /// 見せる先の番号。
    pub index: u32,
    /// ページを見せて焦点を置いた後にすること。
    pub after: After,
}

/// 開いているシート。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Open {
    /// 今のページのウィンドウ。
    pub page: u32,
    /// 開き終えたシートの置き場。開く途中は無い。
    pub shown: Option<Frame>,
    /// 適用したことがあるか (PropertySheetA の答えが 1 になる)。
    pub applied: bool,
    /// 全てのページ。
    pub pages: Vec<Slot>,
    /// 閉じる・適用・切り替えの知らせを送る先のページの番号。切り替えで先の番号になり、番号の前へ挿すと後ろへずれ、削除ではずれないので、
    /// 今のページと違うことがある (guest/sheetpagelist.golden の removed earlier)。
    pub active: u32,
    /// ページを切り替えている間か。この間の WM_ERASEBKGND は何も塗らずに 0 を答える。
    pub switching: bool,
    /// 切り替えで隠し、次のシートの WM_PAINT で WM_NCPAINT を送るページ。無ければ 0。
    pub hidden: u32,
    /// PSM_RESTARTWINDOWS か PSM_REBOOTSYSTEM で求められた、閉じる時の答え。求められていなければ 0。
    pub restart: u32,
    /// 今の適用は PSM_APPLY が頼んだものか。適用のボタンと違い、適用の後の知らせを送らず TRUE を答える。
    pub asked: bool,
    /// ページのアイコンを並べた画像の並び。シートの WM_DESTROY で壊す。無ければ 0。
    pub images: u32,
    /// モードレスのシートなら、WM_NCDESTROY で返すブロック。
    pub modeless: Option<Held>,
}

impl Open {
    /// ページを一つも見せずに終えるシート。`images` はページのアイコンの並び。
    pub(super) const fn closing(pages: Vec<Slot>, images: u32) -> Self {
        Self { page: 0, shown: None, applied: false, pages, active: 0, switching: false, hidden: 0, restart: 0, asked: false, images, modeless: None }
    }

    /// `active` 番目の作ったページのウィンドウ。作っていないか番号にページが無ければ 0 で、知らせは送らない。
    pub(super) fn notified(&self) -> u32 {
        match self.pages.get(sake_num::host_len(self.active)) {
            Some(page) => page.window,
            None => 0,
        }
    }
}

/// ページへ知らせを送っているシート。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Closing {
    /// シートのウィンドウ。
    pub hwnd: u32,
    /// 今のページのウィンドウ。
    pub page: u32,
    /// ページへ送る PSHNOTIFY。
    pub header: u32,
}

/// 閉じるシートが今のページへ送る知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Notice {
    KillActive,
    Apply,
    ApplyNow,
    Applied,
    QueryCancel,
    Reset,
    Help,
    WizardBack,
    WizardNext,
    WizardFinish,
}

impl Notice {
    /// NMHDR の code。
    pub(super) const fn code(self) -> u32 {
        match self {
            Self::KillActive => PSN_KILLACTIVE,
            Self::Apply | Self::ApplyNow => PSN_APPLY,
            Self::Applied => PSN_APPLIED,
            Self::QueryCancel => PSN_QUERYCANCEL,
            Self::Reset => PSN_RESET,
            Self::Help => PSN_HELP,
            Self::WizardBack => PSN_WIZBACK,
            Self::WizardNext => PSN_WIZNEXT,
            Self::WizardFinish => PSN_WIZFINISH,
        }
    }

    /// PSHNOTIFY の lParam。OK の適用と適用の後の知らせだけが 1 (guest/sheetone.golden・guest/sheetapply.golden)。
    pub(super) const fn lparam(self) -> u32 {
        match self {
            Self::Apply | Self::Applied => 1,
            Self::KillActive | Self::ApplyNow | Self::QueryCancel | Self::Reset | Self::Help | Self::WizardBack | Self::WizardNext | Self::WizardFinish => 0,
        }
    }
}
