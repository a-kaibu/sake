//! 段の持つ、ボタンと打った字と受け取り方の値。

use sake_save::Save;

use crate::listview::keys::Held;

/// 押されたボタン。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mouse {
    /// クライアントの座標。
    pub x: i16,
    /// クライアントの座標。
    pub y: i16,
    /// 右のボタンか。
    pub right: bool,
    /// ダブルクリックか。
    pub double: bool,
    /// Shift と Ctrl。
    pub held: Held,
}

/// ボタンの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Press {
    /// マウスを捕まえて放し、WM_CAPTURECHANGED と NM_RELEASEDCAPTURE を送る。
    Grab(Mouse),
    /// 押した所の手順を行う。
    Click(Mouse),
    /// ボタンが離れるまで捕まえる。
    Capture,
    /// 捕まえを放して WM_CAPTURECHANGED を送る。
    Uncapture,
    /// フォーカスを取る。
    TakeFocus,
    /// フォーカスが `item` に残っていれば、その選びを外す。
    Settle(u32),
    /// NM_RCLICK の答えを受けた。0 なら WM_CONTEXTMENU を自分へ送る。
    Context {
        /// 画面の座標。
        x: i32,
        /// 画面の座標。
        y: i32,
    },
}

/// 打った字で項目を探す段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Typing {
    /// LVN_INCREMENTALSEARCH の答え (lvfi.lParam) を受けた。
    Replied {
        /// 打った字の入れ物。
        typed: u32,
        /// 項目の数え始めの位置と項目の段の高さ。
        height: u32,
    },
    /// 探す順の `rank` 番目から項目を見る。
    Look {
        /// 探す順の番号。
        rank: u32,
        /// フォーカスの項目。
        focus: u32,
        /// 項目の段の高さ。
        height: u32,
        /// 親に文字を問う入れ物 (まだ無ければ 0)。
        buffer: u32,
    },
    /// 親の答えた文字を見る。
    Answered {
        /// 探す順の番号。
        rank: u32,
        /// フォーカスの項目。
        focus: u32,
        /// 項目の段の高さ。
        height: u32,
        /// 親に文字を問う入れ物。
        buffer: u32,
    },
}

/// 呼び出し側の受け取り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Wanted {
    /// LVM_GETITEMTEXT: 写して長さを答える。
    Text,
    /// LVM_GETITEM: TRUE を答える。値は LVITEM の pszText の欄の番地。
    Item(u32),
}

