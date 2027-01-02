//! 段の送るメッセージの引数の中身。

use sake_gdi32::Hgdi;
use sake_save::Save;
use sake_user32_core::dialog::keyboard::KeyMsg;

use super::WindowPos;
use crate::Hwnd;

/// 引数の中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Param {
    /// 値。
    Value(u32),
    /// ダイアログの輪の取り出したキーのメッセージの MSG の写し (引数はスタックに置いた中身のアドレス)。
    Msg(KeyMsg),
    /// WINDOWPOS (引数はスタックに置いた中身のアドレス)。手続きが中身を変えたら扱わない。
    Pos(WindowPos),
    /// 送る間だけのウィンドウの DC (描ける範囲は更新の領域、無ければクライアントの全体)。
    Dc,
    /// 送る間だけのウィンドウの DC。描ける範囲はクライアントの中の長方形 (左・上・右・下) の、もう一つの長方形の外。
    ParentDc {
        /// 描ける長方形。
        area: [i16; 4],
        /// 描けない長方形。
        hole: [i16; 4],
    },
    /// 送る間だけの領域のハンドル (クライアントの一部だけを描き直す WM_NCPAINT。[`crate::exposure::frame_region`] が作る)。
    Region(Hgdi),
    /// 送る間だけの、更新の領域だけに描けるウィンドウの DC (更新の領域が空ならどこにも描けない。Windows 実機 guest/formmove.golden・drawbar.golden の bar.again の後の画素)。
    UpdateDc,
    /// 送る間だけの、覚えた枠の描き直しの領域 ([`crate::User::exposed`]) の HRGN (見えるまま動かしたウィンドウの WM_NCPAINT)。
    Exposed(Hwnd),
    /// WM_NCPAINT の wParam: ウィンドウの描き直す領域 (画面の座標。[`crate::grow::repaint`]) が全体なら 1、他は送る間だけの領域のハンドル。
    Repaint(Hwnd),
    /// WM_GETMINMAXINFO の MINMAXINFO (送るときのウィンドウの枠から)。
    MinMax(Hwnd),
    /// WM_NCCALCSIZE (wParam 1) の NCCALCSIZE_PARAMS: 移す先の長方形 ([`crate::User::placing`])、
    /// 今のウィンドウとクライアントの長方形、WINDOWPOS (後ろの窓 `after`、`flags`)。
    CalcSize {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
    },
    /// 送るときのウィンドウの位置と大きさの WINDOWPOS ([`crate::moving::standing`])。手続きが中身を変えたら扱わない。
    Placed {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
    },
    /// [`Param::Placed`] に、動かすか枠を変える前のクライアントから変わらないもの (大きさ・左上) の旗も立てたもの。
    Reshaped {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順で前に置くウィンドウ。
        after: u32,
        /// SWP_* の組。
        flags: u32,
        /// 動かすか枠を変える前のクライアントの長方形 (画面の座標)。
        since: crate::Rect,
    },
    /// WM_STYLECHANGING・WM_STYLECHANGED の STYLESTRUCT (前と後の様式)。手続きが中身を変えたら扱わない。
    Style([u32; 2]),
    /// 一覧の項目の知らせの構造体 ([`crate::derived::list::note_bytes`])。
    Item(crate::derived::list::Note),
    /// 送るときのコントロールの状態の知らせ ([`crate::inherited::notice_bytes`])。
    Notice(crate::inherited::Notice),
    /// 文字を問う NMLVDISPINFO ([`crate::inherited::listview::ask_bytes`])。
    ListAsk {
        /// 一覧。
        list: Hwnd,
        /// 問う項目。
        ask: crate::inherited::listview::Ask,
    },
    /// メニューの行を計るメッセージの中身 ([`crate::menu::measure_message`])。一度の並べ方のメッセージは同じ DC を使う。
    /// WM_UAHMEASUREMENUITEM は、戻った中身が既定の処理の書くものと違えば扱わない。
    Measure {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 計る項目の位置 (`None` は WM_UAHINITMENU)。
        position: Option<u32>,
        /// UAHMENU の旗。
        flags: u32,
        /// 計る DC。
        dc: Hgdi,
        /// 並べ方の最後のメッセージか (返れば DC を消す)。
        last: bool,
    },
    /// 送るときのウィンドウのメニューと、送る間だけのウィンドウの DC の WM_UAHINITMENU の中身 (枠を変えた後に
    /// 送るもの。guest/setmenu.golden)。
    MenuInit(Hwnd),
    /// 送るときのウィンドウのメニューと、送る間だけのウィンドウの DC の WM_UAHDRAWMENU の中身 ([`crate::menu::draw_menu_bytes`])。
    MenuDraw(Hwnd),
    /// 送るときに ComboBox の選んでいる項目の文字と終わりの NUL (選んでいなければ空の文字)。
    Chosen(Hwnd),
    /// 送る間だけのウィンドウの DC で描く、メニューの行の項目の WM_UAHDRAWMENUITEM の中身 ([`crate::menu::draw_item_bytes`])。
    MenuItem {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 最上段の項目の位置。
        position: u32,
    },
    /// 送る間だけの、コントロールの DC (WM_CTLCOLOR* の wParam。[`crate::control::paint::control_dc`])。
    ControlDc {
        /// コントロール。
        control: Hwnd,
        /// 更新の領域を取り出してそこだけに描くか (偽ならクライアントの全体)。
        update: bool,
    },
    /// 画面に出した一覧かその見出しの NM_CUSTOMDRAW (描く前の段)。描く DC は送る間だけ貸す。
    ListPrepaint(Hwnd),
    /// ボタンの NM_CUSTOMDRAW の NMCUSTOMDRAW ([`crate::derived::paint::custom_draw`])。
    CustomDraw {
        /// ボタン。
        button: Hwnd,
        /// 描く DC。
        dc: Hgdi,
        /// CDDS_* の段。
        stage: u32,
    },
    /// WM_GETTEXT の `room` バイトの入れ物。戻った中身がウィンドウの文字でなければ扱わない。
    Text {
        /// 文字のウィンドウ。
        hwnd: Hwnd,
        /// 入れ物の大きさ。
        room: u32,
    },
    /// WM_POWERBROADCAST の lParam の POWERBROADCAST_SETTING。
    PowerSetting(sake_user32_core::power::Setting),
    /// 非活性にする WM_ACTIVATE の wParam: WA_INACTIVE と、送るときに最小化してあればその印。
    Inactive(Hwnd),
}

// 列の段はどれも二つの引数を持ち、列を作るたびに確保される。一番大きい形 (WINDOWPOS の中身) より大きい形を足さない。
const _: () = assert!(size_of::<Param>() <= 32);

/// 送る間だけの GDI のもの。一つのメッセージが渡すのは、どちらか一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Lent {
    /// DC。
    Dc(Hgdi),
    /// 領域。
    Region(Hgdi),
}

// 種類を持っても、送った記録 (列の積み重ねに毎回確保される) はハンドル一つのときより大きくならない。
const _: () = assert!(size_of::<Option<Lent>>() == size_of::<Option<Hgdi>>());
