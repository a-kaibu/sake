//! 列の中で状態を変える段。

use sake_save::Save;
use sake::win::args::Hwnd;
use kome::ThreadId;

/// ボタンがマウスを捕まえているわけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Hold {
    /// 左のボタンを押している。
    #[save(1)]
    Mouse,
    /// スペースのキーを押している。
    #[save(2)]
    Key,
}

/// 状態を変える段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Effect {
    /// 見えるようにし、Z 順の先頭に置き、描き直しを要るにする。
    #[save(1)]
    Show(#[save(1)] Hwnd),
    /// [`Effect::Show`] と同じだが、重なりの順は変えない (SWP_NOZORDER。Windows 実機 guest/enumthread.golden の shown.application)。
    #[save(2)]
    ShowInPlace(#[save(1)] Hwnd),
    /// 見えるようにし、Z 順の先頭に置くが、描き直しを求めない (SWP_NOREDRAW と、様式の書き換え。Windows 実機 guest/bgiwin.golden)。
    #[save(3)]
    Reveal(#[save(1)] Hwnd),
    /// [`Effect::Show`] と同じだが、WS_VISIBLE の子も一緒に見せる (子を描く列を続けて送る)。
    #[save(4)]
    ShowFamily(#[save(1)] Hwnd),
    /// 隠す (重なりの順は変わらない)。
    #[save(5)]
    Hide(#[save(1)] Hwnd),
    /// 様式の書き換えで隠す。前に得た DC の描ける範囲は残る ([`crate::place::style::StyleHidden`])。
    #[save(6)]
    HideByStyle(#[save(1)] Hwnd),
    /// 子に WS_VISIBLE を立てる。それで見えるようになれば、全体の描き直しを求める。
    #[save(7)]
    ShowChild(#[save(1)] Hwnd),
    /// 子から WS_VISIBLE を下ろし、更新の領域を空にする。
    #[save(8)]
    HideChild(#[save(1)] Hwnd),
    /// ウィンドウの枠を描いたことにする (WM_NCPAINT を送った後)。
    #[save(9)]
    Framed(#[save(1)] Hwnd),
    /// 上にあったウィンドウが消えたか現れた長方形 (画面の座標) の、下のウィンドウの描き直しを求める。
    #[save(10)]
    Uncover {
        /// 下のウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 長方形 (画面の座標)。
        #[save(2)]
        rect: crate::Rect,
    },
    /// 活性化とフォーカスのやりとりの相手の、別のスレッドのウィンドウ ([`crate::input::Desktop::partner`]) を替える。
    #[save(11)]
    Partner(#[save(1)] Option<Hwnd>),
    /// スレッドの今のカーソルを替える (WM_SETCURSOR の既定の処理)。
    #[save(12)]
    Point {
        /// スレッド。
        #[save(1)]
        thread: ThreadId,
        /// 新しいカーソル。
        #[save(2)]
        cursor: crate::cursor::Hcursor,
    },
    /// 子を兄弟の並びの中で動かす。
    #[save(13)]
    Reorder {
        /// 子。
        #[save(1)]
        hwnd: Hwnd,
        /// 並びの中の行き先。
        #[save(2)]
        slot: crate::child::arrange::Slot,
    },
    /// ボタンの押した形を替える。
    #[save(14)]
    Press {
        /// ボタン。
        #[save(1)]
        hwnd: Hwnd,
        /// 押しているか。
        #[save(2)]
        pressed: bool,
    },
    /// チェックボックスの印を逆にする。
    #[save(15)]
    Toggle(#[save(1)] Hwnd),
    /// ボタンがマウスを捕まえる。
    #[save(16)]
    Capture {
        /// ボタン。
        #[save(1)]
        hwnd: Hwnd,
        /// 捕まえ方。
        #[save(2)]
        hold: Hold,
    },
    /// ボタンがマウスを捕まえていればやめる。
    #[save(17)]
    Release(#[save(1)] Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置く。
    #[save(18)]
    Activate(#[save(1)] Hwnd),
    /// 活性のウィンドウにし、Z 順の先頭に置くが、前面にはしない (他のアプリが前面のまま)。
    #[save(19)]
    ActivateBehind(#[save(1)] Hwnd),
    /// 前面にしないまま活性のウィンドウにし、Z 順は変えない (同じ組の間の活性の移り)。
    #[save(20)]
    ActivateInPlace(#[save(1)] Hwnd),
    /// 隠れたまま活性のウィンドウにし、前面にも Z 順の先頭にもしない (SetWindowPos で置いた。Windows 実機 guest/widewin.golden)。
    #[save(21)]
    ActivateHidden(#[save(1)] Hwnd),
    /// 前面でなかった活性のウィンドウを前面にする。
    #[save(22)]
    Foreground,
    /// 活性のウィンドウを無くす (他のアプリへ移った)。
    #[save(23)]
    Deactivate,
    /// 活性のウィンドウが終わる: 何も送らずに、活性とその中のフォーカスを無くす (隠れたままのダイアログの EndDialog。Windows
    /// 実機 guest/dlgheld.golden の ended focus)。
    #[save(24)]
    Retire(#[save(1)] Hwnd),
    /// ウィンドウの並びが変わった: カーソルの下のウィンドウへ WM_MOUSEMOVE を作る。
    #[save(25)]
    Arranged,
    /// クライアントの全体を更新の領域にして消去を求める (大きさが 0 だったクライアントを広げた。Windows 実機 guest/swpmove.golden)。
    #[save(26)]
    Invalidate(#[save(1)] Hwnd),
    /// コントロールの全体の描き直しを求める。
    #[save(27)]
    Redraw {
        /// コントロール。
        #[save(1)]
        hwnd: Hwnd,
        /// 消去も求めるか (偽なら、前の求めを変えない)。
        #[save(2)]
        erase: bool,
    },
    /// 更新の領域を空にする (描き直しを済ませた)。
    #[save(28)]
    Validate(#[save(1)] Hwnd),
    /// メニューの行を、非活性の色で (`inactive`) か活性の色で描いたことにする (UAHMENU の旗)。
    #[save(29)]
    BarDrawn {
        /// メニュー。
        #[save(1)]
        menu: u32,
        /// 非活性の色で描くか。
        #[save(2)]
        inactive: bool,
    },
    /// 移す先の長方形 ([`crate::User::placing`]) を忘れる (長方形の変わらない MoveWindow の WM_WINDOWPOSCHANGING の後)。
    #[save(30)]
    Unplace(#[save(1)] Hwnd),
    /// 見えるウィンドウのクライアントが、前の大きさ `before` (幅と高さ) から左上を保って広がった: 面の画素を新しい行の
    /// 幅へ並べ直し、広がった所だけを更新の領域に足して消去を求める ([`crate::grow::grown`])。
    #[save(31)]
    Grown {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 前のクライアントの幅と高さ。
        #[save(2)]
        before: (u32, u32),
    },
    /// 様式を替える (WM_STYLECHANGING と WM_STYLECHANGED の間。SetWindowLongA と、システムのクラスの手続きが自分で棒を外す [`crate::derived`])。
    #[save(32)]
    Style {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 新しい様式。
        #[save(2)]
        value: u32,
    },
    /// 拡張様式を替える (WM_STYLECHANGING と WM_STYLECHANGED の間。DragAcceptFiles)。
    #[save(33)]
    ExStyle {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 新しい拡張様式。
        #[save(2)]
        value: u32,
    },
    /// WS_DISABLED を替える (WM_CANCELMODE と WM_ENABLE の間)。
    #[save(34)]
    Disabled {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 止めるか。
        #[save(2)]
        disabled: bool,
    },
    /// Z 順の先頭へ置く。
    #[save(35)]
    Raise(#[save(1)] Hwnd),
    /// 描いたウィンドウの面をホストへ見せる ([`sake_gdi32::windowed::WindowSurfaces::present`])。
    #[save(36)]
    Present(#[save(1)] Hwnd),
    /// 押しボタンを既定にするか、既定をやめる。
    #[save(37)]
    Default {
        /// 押しボタン。
        #[save(1)]
        hwnd: Hwnd,
        /// 既定か。
        #[save(2)]
        default: bool,
    },
    /// 大きさを変えずに、移す先の長方形 ([`crate::User::placing`]) へ、子孫も一緒に動かす (位置だけの変わる MoveWindow・SetWindowPos)。
    #[save(38)]
    Slide(#[save(1)] Hwnd),
    /// 見せたダイアログの中の子を、WM_NCPAINT から描き直しの要るものにする。
    #[save(39)]
    Expose(#[save(1)] Hwnd),
    /// 見える親の中で、左上を変えずに大きさを `old` から変えた子の、変わった所を描き直しの要るものにする ([`crate::exposure::resized`])。
    #[save(40)]
    Resized {
        /// 子。
        #[save(1)]
        hwnd: Hwnd,
        /// 前の長方形 (画面の座標)。
        #[save(2)]
        old: crate::Rect,
    },
    /// 最小化したものにし、画面の外を移す先にする ([`crate::iconic::park`])。
    #[save(41)]
    Park {
        /// ウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// Z 順を変えるか。
        #[save(2)]
        order: crate::iconic::Order,
    },
    /// 元に戻したものにし、最小化する前の長方形を移す先にする ([`crate::iconic::unpark`])。
    #[save(42)]
    Unpark(#[save(1)] Hwnd),
    /// 大きさを変えずに動かした見える子の、親の変わった所を描き直しの要るものにする ([`crate::exposure::slid`])。
    #[save(43)]
    Slid {
        /// 子。
        #[save(1)]
        hwnd: Hwnd,
        /// 動かす前の長方形。
        #[save(2)]
        old: crate::Rect,
    },
    /// 隠れた最上位のウィンドウの重なりの順を、SetWindowPos の後ろの窓 `after` の通りに替える。
    #[save(44)]
    Restack {
        /// 動かすウィンドウ。
        #[save(1)]
        hwnd: Hwnd,
        /// 後ろの窓の語。
        #[save(2)]
        after: u32,
    },
    /// 見せてすぐ描く子の下を、親の更新の領域から除く (UpdateWindow と同じ。[`crate::Window::release`])。
    #[save(45)]
    ReleaseUnder(#[save(1)] Hwnd),
    /// Edit の選択を空にして、キャレットを置く (押した所。フォーカスを移した後で置くので、EN_SETFOCUS で替えた選択は上書きする)。
    #[save(46)]
    Caret {
        /// Edit。
        #[save(1)]
        hwnd: Hwnd,
        /// キャレットの位置。
        #[save(2)]
        at: u32,
    },
    /// IME の状態の窓を開いたことにする (同じスレッドの中でフォーカスが移り、開いたままの窓を引き継ぐ)。
    #[save(47)]
    StatusOpen(#[save(1)] Hwnd),
    /// IME の状態の窓を閉じたことにする (同じウィンドウへフォーカスを移し直すときは、開閉を知らせない)。
    #[save(48)]
    StatusClose(#[save(1)] Hwnd),
    /// 様式に WS_MAXIMIZE を立てる (最大化の表示)。
    #[save(50)]
    Zoom(#[save(1)] Hwnd),
    /// 子を次の親の子の並びの先頭へ移し、親のクライアントからの位置を保って置き直す (SetParent)。
    #[save(49)]
    Reparent {
        /// 子。
        #[save(1)]
        hwnd: Hwnd,
        /// 次の親。
        #[save(2)]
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
