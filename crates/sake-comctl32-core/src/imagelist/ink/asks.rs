//! 外への頼みと答え。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::packed::Pixels;
use sake_gdi32_core::surface::{Depth, Rgb};
use sake_winapi::step::Ask;

use super::Cmd;
use crate::imagelist::List;

/// ビットマップの幅と高さと深さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// 画素の深さ。
    pub depth: Depth,
}

/// アイコンの色の面。
#[derive(Debug, PartialEq, Eq)]
pub enum Colors {
    /// 色の面が無い。
    None,
    /// 色の面の画素と、アルファを持てば各画素の上の 8 ビット。
    Drawn(Pixels),
    /// Windows の絵。
    Artwork,
}

/// アイコンの面の写し。
#[derive(Debug, PartialEq, Eq)]
pub struct Glyph {
    /// 幅と高さ。
    pub size: sake_geom::Size<u32>,
    /// マスクの画素 (色の面が無ければ、下の半分は XOR の面)。
    pub mask: Vec<Rgb>,
    /// 色の面。
    pub colors: Colors,
}

/// 描く前に尋ねること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Survey {
    /// 色の帯の幅と高さ。
    pub image: sake_geom::Size<u32>,
    /// マスクの帯の幅と高さ (無ければ色の帯と同じ)。
    pub mask: sake_geom::Size<u32>,
    /// 尋ねた色が色の帯の形式でそのまま入るか。
    pub holds: bool,
    /// 選んだ項目の背景の色 (COLOR_HIGHLIGHT)。
    pub highlight: u32,
}

/// 外への頼み。`api` は拒むときに付ける関数の名前。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// 手順を順に行う。
    Run {
        /// 関数の名前。
        api: &'static str,
        /// 手順。
        commands: Vec<Cmd>,
    },
    /// ビットマップの形を尋ねる。
    Probe {
        /// 関数の名前。
        api: &'static str,
        /// ビットマップ。
        bitmap: Hgdi,
    },
    /// 帯の大きさと色を尋ねる。
    Survey {
        /// 関数の名前。
        api: &'static str,
        /// 色の帯。
        image: Hgdi,
        /// マスクの帯。
        mask: Option<Hgdi>,
        /// 色の帯にそのまま入るかを尋ねる色。
        color: Rgb,
    },
    /// 手順を行ってから、二つのビットマップの面でアイコンを作り、手順で作ったビットマップを消す。
    Faces {
        /// 関数の名前。
        api: &'static str,
        /// 手順。
        commands: Vec<Cmd>,
        /// 面の幅と高さ。
        size: sake_geom::Size<u32>,
        /// 色の面のビットマップ。
        color: super::Bitmap,
        /// マスクの面のビットマップ。
        mask: super::Bitmap,
    },
    /// 並びを覚える。
    Insert(List),
    /// ビットマップの矩形の画素を読む。
    Pixels {
        /// 関数の名前。
        api: &'static str,
        /// ビットマップ。
        bitmap: Hgdi,
        /// 左上と大きさ。
        area: [i32; 4],
    },
    /// アイコンの面を写し取る。
    Icon {
        /// 関数の名前。
        api: &'static str,
        /// アイコンのハンドル。
        icon: u32,
    },
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// [`Request::Run`]。作ったビットマップ (作った順)。
    Ran(Vec<Hgdi>),
    /// [`Request::Probe`]。
    Shape(Shape),
    /// [`Request::Faces`]。作ったアイコンのハンドル。
    Made(u32),
    /// [`Request::Insert`]。ハンドル。
    Handle(u32),
    /// [`Request::Survey`]。
    Surveyed(Survey),
    /// [`Request::Pixels`]。行の順の画素。
    Pixels(Vec<Option<u32>>),
    /// [`Request::Icon`]。無いハンドルなら `None`。
    Icon(Option<Glyph>),
}

impl Ask for Request {
    type Reply = Told;
}
