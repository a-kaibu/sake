//! 描く先の画素は gdi32 の持ち物なので、面に触れる関数は一行ずつの読み書きを殻に頼む。

use core::ops::Range;

use sake_gdi32_core::dc::Hgdi;
use sake_winapi::error::WinError;
use sake_winapi::step::Ask;

use crate::format::Format;
use crate::frame::Strip;
use crate::frame::cells::Cells;
use crate::surface::Aim;

/// 面に触れる関数の頼み。`api` は、描く先が扱えないときの訳に付ける関数の名前。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Surfacing {
    /// DC が何か。
    Aim(Hgdi),
    /// DC の描く先の、面の行 `rows` の画素の値を読む。
    Read {
        /// 関数の名前。
        api: &'static str,
        /// DC。
        dc: Hgdi,
        /// 下から数えた行。
        rows: Range<u32>,
    },
    /// DC の描く先の、面の行 `first` からの行を画素の値 `rows` にする。
    Write {
        /// 関数の名前。
        api: &'static str,
        /// DC。
        dc: Hgdi,
        /// 下から数えた初めの行。
        first: u32,
        /// 行の順の、左からの画素の値。
        rows: Strip,
    },
    /// 形式 `format` の面の画素を、DC の描く先に置くときの値。
    Cells {
        /// DC。
        dc: Hgdi,
        /// 面の形式。
        format: Format,
    },
    /// 呼んだスレッドの最後のエラーを `WinError` にする。
    Fail(WinError),
}

/// [`Surfacing`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Surfaced {
    /// DC が何か。ウィンドウの全体の DC は `None`。
    Aim(Option<Aim>),
    /// 読んだ行。描く先の外の行は無い。
    Rows(Vec<Vec<u32>>),
    /// 画素の置き方。
    Cells(Cells),
    /// 書いた、または最後のエラーにした。書いた画素の置き場を返す。
    Written(Vec<u32>),
}

impl Ask for Surfacing {
    type Reply = Surfaced;
}
