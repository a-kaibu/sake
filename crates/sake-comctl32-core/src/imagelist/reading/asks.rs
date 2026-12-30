//! 読み取りの続きと、外への頼みと答え。

use sake_gdi32_core::dc::Hgdi;
use sake_gdi32_core::packed::Pixels;
use sake_save::Save;
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::Ask;

use super::Reading;
use crate::imagelist::List;
use crate::stream::Strip;

/// 途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// IStream::Read が戻った。
    Read(Box<Reading>),
    /// 色の帯の DIB セクションを作った。
    Sectioned(Box<Reading>),
    /// 帯の装置のビットマップを作った。
    Made(Box<Reading>, Strip),
    /// 作りかけの帯を消した。残りを消して NULL を返す。
    Abandoned(Option<u32>),
    /// 並びを覚えた。
    Inserted,
    /// 最後のエラーを 0 にした。値は並びのハンドル。
    Cleared(u32),
}

/// 外への頼み。
#[derive(Debug, PartialEq, Eq)]
pub enum Request {
    /// IStream::Read を呼ぶ。
    Read(Invoke),
    /// ビットマップを消す。
    Delete(Hgdi),
    /// 幅と高さの 32 ビットの DIB セクションを作る。
    Section {
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
    },
    /// 装置のビットマップを作る (`strip` がマスクなら白黒)。
    Bitmap {
        /// 色かマスクか。
        strip: Strip,
        /// 幅。
        width: u32,
        /// 高さ。
        height: u32,
        /// 画素。
        pixels: Pixels,
    },
    /// 並びを覚える。
    Insert(List),
    /// 最後のエラーを 0 にする。
    ClearError,
}

/// 頼みの答え。
#[derive(Debug, PartialEq, Eq)]
pub enum Told {
    /// Read の戻り値と、読み戻した中身。
    Returned(Returned),
    /// [`Request::Section`]。ビットマップと画素のメモリの先頭。
    Section(Hgdi, u32),
    /// [`Request::Bitmap`]。
    Bitmap(Hgdi),
    /// [`Request::Insert`]。ハンドル。
    Handle(u32),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Request {
    type Reply = Told;
}
