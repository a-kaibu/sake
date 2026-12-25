//! 列の中で状態を変える段。

use crate::win::user32::Hwnd;
use kome::ThreadId;

/// ボタンがマウスを捕まえているわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// 左のボタンを押している。
    Mouse,
    /// スペースのキーを押している。
    Key,
}

/// 状態を変える段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 見えるようにし、Z 順の先頭に置き、描き直しを要るにする。
    Show(Hwnd),
    /// [`Effect::Show`] と同じだが、重なりの順は変えない (SWP_NOZORDER。Windows 実機 guest/enumthread.golden の shown.application)。
    ShowInPlace(Hwnd),
    /// 見えるようにし、Z 順の先頭に置くが、描き直しを求めない (SWP_NOREDRAW と、様式の書き換え。Windows 実機 guest/bgiwin.golden)。
    Reveal(Hwnd),
    /// [`Effect::Show`] と同じだが、WS_VISIBLE の子も一緒に見せる (子を描く列を続けて送る)。
    ShowFamily(Hwnd),
    /// 隠す (重なりの順は変わらない)。
    Hide(Hwnd),
    /// 様式の書き換えで隠す。前に得た DC の描ける範囲は残る ([`crate::win::user32::place::style::StyleHidden`])。
    HideByStyle(Hwnd),
    /// 子に WS_VISIBLE を立てる。それで見えるようになれば、全体の描き直しを求める。
    ShowChild(Hwnd),
    /// 子から WS_VISIBLE を下ろし、更新の領域を空にする。
    HideChild(Hwnd),
    /// ウィンドウの枠を描いたことにする (WM_NCPAINT を送った後)。
    Framed(Hwnd),
    /// 上にあったウィンドウが消えたか現れた長方形 (画面の座標) の、下のウィンドウの描き直しを求める。
    Uncover {
        /// 下のウィンドウ。
        hwnd: Hwnd,
        /// 長方形 (画面の座標)。
        rect: crate::win::user32::Rect,
    },
    /// 活性化とフォーカスのやりとりの相手の、別のスレッドのウィンドウ ([`crate::win::user32::input::Desktop::partner`]) を替える。
    Partner(Option<Hwnd>),
    /// スレッドの今のカーソルを替える (WM_SETCURSOR の既定の処理)。
    Point {
        /// スレッド。
        thread: ThreadId,
        /// 新しいカーソル。
        cursor: crate::win::user32::cursor::Hcursor,
    },
    /// 子を兄弟の並びの中で動かす。
    Reorder {
        /// 子。
        hwnd: Hwnd,
        /// 並びの中の行き先。
        slot: crate::win::user32::child::arrange::Slot,
    },
    /// ボタンの押した形を替える。
    Press {
        /// ボタン。
        hwnd: Hwnd,
        /// 押しているか。
        pressed: bool,
    },
    /// チェックボックスの印を逆にする。
    Toggle(Hwnd),
    /// ボタンがマウスを捕まえる。
    Capture {
        /// ボタン。
        hwnd: Hwnd,
        /// 捕まえ方。
        hold: Hold,
    },
    /// ボタンがマウスを捕まえていればやめる。
    Release(Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置く。
    Activate(Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置くが、前面にはしない (他のアプリが前面のまま)。
    ActivateBehind(Hwnd),
    /// 前面にしないまま活性のウィンドウにし、Z 順は変えない (同じ組の間の活性の移り)。
    ActivateInPlace(Hwnd),
    /// 隠れたまま活性のウィンドウにし、前面にも Z 順の先頭にもしない (SetWindowPos で置いた。Windows 実機 guest/widewin.golden)。
    ActivateHidden(Hwnd),
    /// 前面でなかった活性のウィンドウを前面にする。
    Foreground,
    /// 活性のウィンドウを無くす (他のアプリへ移った)。
    Deactivate,
    /// 活性のウィンドウが終わる: 何も送らずに、活性とその中のフォーカスを無くす (隠れたままのダイアログの EndDialog。Windows
    /// 実機 guest/dlgheld.golden の ended focus)。
    Retire(Hwnd),
    /// ウィンドウの並びが変わった: カーソルの下のウィンドウへ WM_MOUSEMOVE を作る。
    Arranged,
    /// クライアントの全体を更新の領域にして消去を求める (大きさが 0 だったクライアントを広げた。Windows 実機 guest/swpmove.golden)。
    Invalidate(Hwnd),
    /// コントロールの全体の描き直しを求める。
    Redraw {
        /// コントロール。
        hwnd: Hwnd,
        /// 消去も求めるか (偽なら、前の求めを変えない)。
        erase: bool,
    },
    /// 更新の領域を空にする (描き直しを済ませた)。
    Validate(Hwnd),
    /// メニューの行を、非活性の色で (`inactive`) か活性の色で描いたことにする (UAHMENU の旗)。
    BarDrawn {
        /// メニュー。
        menu: u32,
        /// 非活性の色で描くか。
        inactive: bool,
    },
    /// 移す先の長方形 ([`crate::win::user32::User::placing`]) を忘れる (長方形の変わらない MoveWindow の WM_WINDOWPOSCHANGING の後)。
    Unplace(Hwnd),
    /// 見えるウィンドウのクライアントが、前の大きさ `before` (幅と高さ) から左上を保って広がった: 面の画素を新しい行の
    /// 幅へ並べ直し、広がった所だけを更新の領域に足して消去を求める ([`crate::win::user32::grow::grown`])。
    Grown {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 前のクライアントの幅と高さ。
        before: (u32, u32),
    },
    /// 様式を替える (WM_STYLECHANGING と WM_STYLECHANGED の間。SetWindowLongA と、システムのクラスの手続きが自分で棒を外す [`crate::win::user32::derived`])。
    Style {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 新しい様式。
        value: u32,
    },
    /// 拡張様式を替える (WM_STYLECHANGING と WM_STYLECHANGED の間。DragAcceptFiles)。
    ExStyle {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 新しい拡張様式。
        value: u32,
    },
    /// WS_DISABLED を替える (WM_CANCELMODE と WM_ENABLE の間)。
    Disabled {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 止めるか。
        disabled: bool,
    },
    /// Z 順の先頭へ置く。
    Raise(Hwnd),
    /// 描いたウィンドウの面をホストへ見せる ([`crate::win::user32::paint::present`])。
    Present(Hwnd),
    /// 押しボタンを既定にするか、既定をやめる。
    Default {
        /// 押しボタン。
        hwnd: Hwnd,
        /// 既定か。
        default: bool,
    },
    /// 大きさを変えずに、移す先の長方形 ([`crate::win::user32::User::placing`]) へ、子孫も一緒に動かす (位置だけの変わる MoveWindow・SetWindowPos)。
    Slide(Hwnd),
    /// 見せたダイアログの中の子を、WM_NCPAINT から描き直しの要るものにする。
    Expose(Hwnd),
    /// 見える親の中で、左上を変えずに大きさを `old` から変えた子の、変わった所を描き直しの要るものにする ([`crate::win::user32::exposure::resized`])。
    Resized {
        /// 子。
        hwnd: Hwnd,
        /// 前の長方形 (画面の座標)。
        old: crate::win::user32::Rect,
    },
}
