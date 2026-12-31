//! 呼び戻しへ順に渡すだけの gdi32 の関数 `LineDDA` と `EnumObjects`。
//!
//! CI の Windows (guest/linedda.golden、guest/enumobj.golden) で測った規則は docs/measured/gdi32.md。

pub mod dda;
pub mod objects;

/// 呼び戻し一回。
#[derive(Debug, PartialEq, Eq)]
pub struct Callout {
    /// 呼び戻し。
    pub target: u32,
    /// 呼び戻しへ渡すもの。
    pub passed: Passed,
    /// 呼び戻しに渡す lParam。
    pub data: u64,
}

/// 呼び戻しの lParam の前の引数。
#[derive(Debug, PartialEq, Eq)]
pub enum Passed {
    /// `LineDDA` の画素の座標。
    Point {
        /// 横。
        x: i32,
        /// 縦。
        y: i32,
    },
    /// `EnumObjects` の LOGPEN か LOGBRUSH。
    Object(Vec<u8>),
}

impl sake_winapi::step::Ask for Callout {
    type Reply = u32;
}
