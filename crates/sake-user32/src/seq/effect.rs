//! 列の中で状態を変える段。

use sake_save::Save;
use sake::win::args::Hwnd;
use kome::ThreadId;
pub use sake_user32_core::control::Hold;

/// 状態を変える段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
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
    /// 様式の書き換えで隠す。前に得た DC の描ける範囲は残る ([`crate::place::style::StyleHidden`])。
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
        rect: crate::Rect,
    },
    /// 開いた子の枠を変えた: 親の子の長方形の所と、子の前と後のクライアントの違う所を描き直す (guest/paneadd.golden)。
    Rebarred {
        /// 子。
        hwnd: Hwnd,
        /// 前のクライアント (画面の座標)。
        old: crate::Rect,
    },
    /// 活性化とフォーカスのやりとりの相手の、別のスレッドのウィンドウ ([`crate::input::Desktop::partner`]) を替える。
    Partner(Option<Hwnd>),
    /// スレッドの今のカーソルを替える (WM_SETCURSOR の既定の処理)。
    Point {
        /// スレッド。
        thread: ThreadId,
        /// 新しいカーソル。
        cursor: crate::cursor::Hcursor,
    },
    /// 子を兄弟の並びの中で動かす。
    Reorder {
        /// 子。
        hwnd: Hwnd,
        /// 並びの中の行き先。
        slot: crate::child::arrange::Slot,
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
    /// 移す先の長方形 ([`crate::User::placing`]) を忘れる (長方形の変わらない MoveWindow の WM_WINDOWPOSCHANGING の後)。
    Unplace(Hwnd),
    /// 移す先の長方形を今の長方形にする (位置も大きさも変えずに枠を測り直す WM_NCCALCSIZE の前)。
    Unmoved(Hwnd),
    /// 移す先の長方形を置く (全画面の枠の作り直しの後、画面の全体へ移す前)。
    Placing {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 移す先の長方形 (画面の座標)。
        rect: crate::Rect,
    },
    /// 見えるウィンドウのクライアントが、前の大きさ `before` (幅と高さ) から左上を保って広がった: 面の画素を新しい行の
    /// 幅へ並べ直し、広がった所だけを更新の領域に足して消去を求める ([`crate::grow::grown`])。
    Grown {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 前のクライアントの幅と高さ。
        before: sake_geom::Size<u32>,
    },
    /// 様式を替える (WM_STYLECHANGING と WM_STYLECHANGED の間。SetWindowLongA と、システムのクラスの手続きが自分で棒を外す [`crate::derived`])。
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
    /// 描いたウィンドウの面をホストへ見せる ([`sake_gdi32::windowed::WindowSurfaces::present`])。
    Present(Hwnd),
    /// 押しボタンを既定にするか、既定をやめる。
    Default {
        /// 押しボタン。
        hwnd: Hwnd,
        /// 既定か。
        default: bool,
    },
    /// 大きさを変えずに、移す先の長方形 ([`crate::User::placing`]) へ、子孫も一緒に動かす (位置だけの変わる MoveWindow・SetWindowPos)。
    Slide(Hwnd),
    /// 大きさを替えた子をその場で描かず、次の WM_PAINT で枠から描くものにする ([`crate::exposure::postponed`])。
    Postponed(Hwnd),
    /// 一覧のスクロールバーが出入りしたか動いた ([`crate::exposure::rebarred_list`])。
    ListBars {
        /// 一覧。
        hwnd: Hwnd,
        /// バーが消えてクライアントが広がったので、全体を描き直す。
        whole: bool,
    },
    /// 見せたダイアログの中の子を、WM_NCPAINT から描き直しの要るものにする。
    Expose(Hwnd),
    /// 見える親の中で、左上か大きさを `old` から変えた子の、変わった所を描き直しの要るものにする ([`crate::exposure::resized`])。
    Resized {
        /// 子。
        hwnd: Hwnd,
        /// 前の長方形 (画面の座標)。
        old: crate::Rect,
        /// 前のクライアントの大きさ。
        client: sake_geom::Size<u32>,
        /// 大きさを替える前に描き直しを待っていたか。
        waited: bool,
    },
    /// 最小化したものにし、画面の外を移す先にする ([`crate::iconic::park`])。
    Park {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// Z 順を変えるか。
        order: crate::iconic::Order,
    },
    /// 元に戻したものにし、最小化する前の長方形を移す先にする ([`crate::iconic::unpark`])。
    Unpark(Hwnd),
    /// 隠れた最上位のウィンドウの重なりの順を、SetWindowPos の後ろの窓 `after` の通りに替える。
    Restack {
        /// 動かすウィンドウ。
        hwnd: Hwnd,
        /// 後ろの窓の語。
        after: u32,
    },
    /// 見せてすぐ描く子の下を、親の更新の領域から除く (UpdateWindow と同じ。[`crate::Window::release`])。
    ReleaseUnder(Hwnd),
    /// Edit の選択を空にして、キャレットを置く (押した所。フォーカスを移した後で置くので、EN_SETFOCUS で替えた選択は上書きする)。
    Caret {
        /// Edit。
        hwnd: Hwnd,
        /// キャレットの位置。
        at: u32,
    },
    /// IME の状態の窓を開いたことにする (同じスレッドの中でフォーカスが移り、開いたままの窓を引き継ぐ)。
    StatusOpen(Hwnd),
    /// IME の状態の窓を閉じたことにする (同じウィンドウへフォーカスを移し直すときは、開閉を知らせない)。
    StatusClose(Hwnd),
    /// 様式に WS_MAXIMIZE を立てる (最大化の表示)。
    Zoom(Hwnd),
    /// 子を次の親の子の並びの先頭へ移し、親のクライアントからの位置を保って置き直す (SetParent)。
    Reparent {
        /// 子。
        hwnd: Hwnd,
        /// 次の親。
        parent: Hwnd,
    },
}

impl Effect {
    /// 最上位のウィンドウを、消去と描き直しを求めて見せる段か。Windows は初めて見せるときに DLL を読み込む ([`sake::win::companions::Deed::Show`])。
    ///
    /// # 契約
    /// - 後: [`Effect::Show`]・[`Effect::ShowInPlace`]・[`Effect::ShowFamily`] なら真 @test(sake::guests procmods::the_default_host_matches_windows)
    pub(crate) const fn shows_top(&self) -> bool {
        matches!(self, Effect::Show(_) | Effect::ShowInPlace(_) | Effect::ShowFamily(_))
    }
}
