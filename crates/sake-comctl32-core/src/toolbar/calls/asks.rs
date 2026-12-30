//! 帯の手続きの外への頼みと、その答え。

use sake_geom::{Rect, Size};
use sake_winapi::args::Hwnd;
use sake_winapi::step::Ask;

use super::super::Label;
use super::super::paint::Draw;
use crate::outside::Function;

/// ウィンドウの様子。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Seen {
    /// 様式。
    pub style: u32,
    /// ウィンドウの矩形。
    pub window: Rect<i32>,
    /// 子なら親。
    pub parent: Option<Hwnd>,
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// ウィンドウの様子。
    Seen(Hwnd),
    /// クライアントの幅と高さ。
    Client(Hwnd),
    /// Common-Controls 6 の manifest のあるプロセスか。
    Version6,
    /// ウィンドウの様式に帯の様式を足す ([`super::added`])。
    Restyle {
        /// ウィンドウ。
        hwnd: Hwnd,
        /// 帯が持つ様式。
        own: u32,
        /// CREATESTRUCT の様式。
        created: u32,
    },
    /// 帯の書体を作る。
    CreateFont,
    /// 書体を消す。
    DeleteFont(u32),
    /// 書体で UTF-16 の文字を ANSI にして測る。
    Measure {
        /// 書体。
        font: u32,
        /// 文字。
        units: Vec<u16>,
    },
    /// 画像の並びの画像の大きさ。
    ImageSize(u32),
    /// ToolbarWindow32 のクラスのアトム。
    Atom,
    /// 他の DLL の関数を呼ぶ。
    Call(Function, Vec<u32>),
    /// 非クライアントの仕切り線を描く。上の線と下の線の矩形。
    Divider(Hwnd, [Rect<i32>; 2]),
    /// DC の矩形を面の色で塗る。
    Face {
        /// DC。
        dc: u32,
        /// 左・上・右・下。
        rect: [i32; 4],
    },
    /// DC に帯のボタンを描く。
    Paint {
        /// DC。
        dc: u32,
        /// 帯の書体。
        font: u32,
        /// 画像の並び。
        images: u32,
        /// 描くもの。
        draws: Vec<Draw>,
        /// ボタンごとの文字。
        texts: Vec<Option<Vec<u8>>>,
    },
    /// 0 で埋めたヒープのブロックを取る。
    Allocate(u32),
    /// ヒープのブロックを返す。
    Release(u32),
}

/// 頼みの答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Seen`]。無いウィンドウは `None`。
    Seen(Option<Seen>),
    /// [`Request::Client`]。無いウィンドウは `None`。
    Client(Option<(u32, u32)>),
    /// [`Request::Version6`]。
    Version6(bool),
    /// [`Request::Restyle`]。子の親と、足す前の様式。無いウィンドウと子でないウィンドウは `None`。
    Restyled(Option<(Hwnd, u32)>),
    /// 書体・アトム・呼んだ関数の答え。
    Value(u32),
    /// [`Request::Measure`]。ANSI にできない文字は `None`。
    Label(Option<Label>),
    /// [`Request::ImageSize`]。無い並びは `None`。
    ImageSize(Option<Size<i32>>),
    /// [`Request::Allocate`]。ヒープが尽きたら `None`。
    Block(Option<u32>),
    /// [`Request::Release`]。返せたか。
    Freed(bool),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}
