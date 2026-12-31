//! SysTreeView32 の処理がホストへ頼むこと、返る答え、途中で止まった所の続き。

use sake_geom::Point;
use sake_save::Save;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Ask;

use super::super::flow::Flow;
use super::{Canvas, Facts, Painting, Press, items};

/// メッセージを渡す関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Forward {
    /// SendMessageA。
    Send,
    /// DefWindowProcA。
    Default,
}

/// 外への頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Call {
    /// 窓の様子を問う。
    Facts(Hwnd),
    /// 既定の書体を作る。
    Font,
    /// 書体 `font` で名前の幅を測る。
    Measure {
        /// 書体。
        font: u32,
        /// 名前のバイト。
        text: Vec<u8>,
    },
    /// 親へ WM_NOTIFY を送る。入れ物は貸して読み戻す。
    Tell {
        /// 親。
        parent: Hwnd,
        /// 子の番号 (wParam)。
        id: u32,
        /// 知らせの構造体。
        block: Vec<u8>,
    },
    /// 窓の手続きか既定の手続きを呼ぶ。
    Send {
        /// 呼ぶ関数。
        to: Forward,
        /// 宛先。
        hwnd: Hwnd,
        /// 番号。
        message: u32,
        /// wParam。
        wparam: u32,
        /// lParam。
        lparam: u32,
    },
    /// 縦のスクロールバーの様式を付けるか外す。
    Scrollbar {
        /// 窓。
        hwnd: Hwnd,
        /// 付けるか。
        shown: bool,
    },
    /// 書体を消す。
    Delete(u32),
    /// 書体の tmHeight を問う。
    Tall(u32),
    /// BeginPaint。
    BeginPaint(Hwnd),
    /// EndPaint。
    EndPaint {
        /// 窓。
        hwnd: Hwnd,
        /// BeginPaint の返した PAINTSTRUCT。
        block: Vec<u8>,
    },
    /// 木を描く。
    Draw(Box<Canvas>),
    /// 画像の一覧の画像の大きさ (ImageList_GetIconSize)。答えは下の語が幅、上の語が高さで、無い一覧は 0。
    ImageSize(u32),
    /// InvalidateRect (窓の全体、地は消さない)。
    Invalidate(Hwnd),
    /// SetFocus。
    Focus(Hwnd),
    /// SetCapture。
    Capture(Hwnd),
    /// ReleaseCapture。
    Release,
    /// スレッドのメッセージを一つ取り出す PeekMessageW。入れ物は MSG。
    Peek,
    /// 取り出した MSG を DispatchMessageW で配る。
    Dispatch(Vec<u8>),
    /// 取り出した WM_QUIT を PostQuitMessage で投函し直す。
    Quit(Vec<u8>),
    /// WaitMessage。
    Wait,
    /// ClientToScreen。入れ物は POINT。
    Screen {
        /// 窓。
        hwnd: Hwnd,
        /// クライアントの点。
        at: Point<i32>,
    },
    /// GetMessagePos。
    MessagePos,
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Replied {
    /// 窓の様子 (無い窓は `None`)。
    Facts(Option<Facts>),
    /// 値。
    Value(u32),
    /// 知らせの戻り値と、読み戻した入れ物。
    Told {
        /// 戻り値。
        result: u32,
        /// 入れ物。
        block: Vec<u8>,
    },
}

impl Ask for Call {
    type Reply = Replied;
}

/// 受けたメッセージ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Message {
    /// 窓。
    pub hwnd: Hwnd,
    /// 番号。
    pub message: u32,
    /// wParam。
    pub wparam: u32,
    /// lParam。
    pub lparam: u32,
    /// 呼んだプログラムが 64 ビットか。
    pub wide: bool,
}

/// 手順を進めた後の答え方。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum After {
    /// 手順の答え。
    Flow,
    /// 決まった値。
    Value(u32),
    /// 焦点を受けて選んだ後に、NM_SETFOCUS を知らせる。
    Focused(Message),
    /// マウスで選んだか開いた後に、焦点を移して 0。
    Focus,
    /// キーの操作の後に、親へ WM_CHANGEUISTATE を送って 0。
    Cued,
}

/// 進みかけの手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Running {
    /// 窓。
    pub hwnd: Hwnd,
    /// 手順。
    pub flow: Flow,
    /// 終わった後の答え。
    pub after: After,
}

/// 続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// 窓の様子が届いたら、メッセージを扱う。
    Start(Message),
    /// 画像の一覧の大きさが届いたら、寸法を直して窓の様子を問う。
    Listed(Message),
    /// 窓の様子が届いたら、スクロールバーを合わせて前の一覧を答える。
    Refit(Hwnd, u32),
    /// 書体を作ったら、親に知らせの形を問う。
    Fonted(Hwnd),
    /// 替えた書体の高さを引いた。
    Sized(Hwnd),
    /// 既定の書体を作り直した。
    Remade(Hwnd),
    /// 前の既定の書体を消した。
    Replaced(Hwnd),
    /// 知らせの形が届いたら、WM_CREATE を終える。
    Formatted,
    /// 名前の幅が届いたら、項目を足す。
    Measured(Message, Box<items::Pending>),
    /// 知らせが戻ったら、窓の様子を問い直す。
    Told(Box<Running>),
    /// 様子が届いたら、知らせの答えで手順を進める。
    Resumed(Box<Running>, u32),
    /// TVN_KEYDOWN が戻ったら、キーの動きをする。
    /// 二つ目は、親が 0 でない値を返して続く WM_CHAR をもう捨てることにしたか。
    Pressed(Message, bool),
    /// TVN_GETDISPINFO が戻ったら、TVITEM を書く。
    Displayed(Message, Box<items::Wanted>),
    /// 頼んだことが終わったら、窓 (状態があれば) の答えをする。
    Answer(Hwnd, u32),
    /// 頼んだ関数の戻り値を答える。
    Returned,
    /// BeginPaint が戻ったら、地の色を問う。
    Began(Box<Painting>),
    /// 地のブラシが届いた。
    Coloured(Box<Painting>),
    /// NM_CUSTOMDRAW が戻った。
    Customised(Box<Painting>, u32),
    /// 書体の高さが届いたら描く。
    Lettered(Box<Painting>, u32),
    /// 描き終えた。
    Drawn(Box<Painting>),
    /// マウスの押しの続き。
    Mouse(Box<Press>),
    /// 頼んだことが終わったら、焦点を移して答える。
    Focusing(Hwnd),
    /// 後始末の後で、親へ WM_CHANGEUISTATE を送る。
    Cue(Hwnd),
}
