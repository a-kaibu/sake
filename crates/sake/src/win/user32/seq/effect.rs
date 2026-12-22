//! 列の中で状態を変える段。

use crate::win::user32::Hwnd;

/// 状態を変える段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Effect {
    /// 見えるようにし、Z 順の先頭に置き、描き直しを要るにする。
    Show(Hwnd),
    /// 隠し、Z 順から外す。
    Hide(Hwnd),
    /// ボタンの押した形を替える。
    Press {
        /// ボタン。
        hwnd: Hwnd,
        /// 押しているか。
        pressed: bool,
    },
    /// チェックボックスの印を逆にする。
    Toggle(Hwnd),
    /// マウスを捕まえる。
    Capture(Hwnd),
    /// そのウィンドウがマウスを捕まえていればやめる。
    Release(Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置く。
    Activate(Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置くが、前面にはしない (他のアプリが前面のまま)。
    ActivateBehind(Hwnd),
    /// 前面でなかった活性のウィンドウを前面にする。
    Foreground,
    /// 活性のウィンドウを無くす (他のアプリへ移った)。
    Deactivate,
    /// ウィンドウの並びが変わった: カーソルの下のウィンドウへ WM_MOUSEMOVE を作る。
    Arranged,
    /// クライアントの全体を更新の領域にして消去を求める (大きさが 0 だったクライアントを広げた。Windows 実機 guest/swpmove.golden)。
    Invalidate(Hwnd),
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
}
