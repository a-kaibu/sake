//! Direct2D の、値を受けて値を返す判定と計算。
//!
//! ゲストのメモリも実行の文脈も知らない。`sake-dxgi` の d2d1 が引数を読み、ここで答えを決め、結果を書く。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
mod answers;
pub mod arguments;
pub mod bbrush;
pub mod bitmaps;
pub mod bounds;
pub mod cases;
pub mod cleartype;
pub mod dc;
pub mod drawing;
pub mod effects;
pub mod frames;
pub mod glyphs;
pub mod factory;
pub mod figures;
pub mod handing;
pub mod hosted;
pub mod held;
pub mod image;
pub mod interfaces;
pub mod layer;
pub mod layouts;
pub mod lists;
pub mod made;
pub mod math;
pub mod paints;
pub mod places;
pub mod query;
pub mod release;
pub mod settings;
pub mod shelf;
pub mod sink;
pub mod state;
pub mod stops;
pub mod straight;
pub mod surface;
pub mod surfaces;
pub mod canvases;
pub mod text;
pub mod unknown;
pub mod values;
pub mod wic;
pub mod wictarget;

/// 番地で引く物の参照。
pub trait References {
    /// 番地 `at` の物の参照を一つ増やして、増やした後の数を返す。
    ///
    /// # Errors
    ///
    /// 物でなければ `NotObject`、数があふれれば資源の上限。
    fn add_ref(&mut self, at: u32) -> Result<u32, sake_winapi::step::Halt>;
}

/// 答えを作れない理由。HRESULT と止まり方への訳は `sake-dxgi` が一か所でする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 引数が誤り (E_INVALIDARG)。
    Argument,
    /// 画素の形式と透けの扱いの組が使えない (WINCODEC_ERR_UNSUPPORTEDPIXELFORMAT)。
    PixelFormat,
    /// 大きさが数に入らない (E_OUTOFMEMORY)。
    Memory,
    /// 測っていないので答えを決めない。
    Unmeasured(Unmeasured),
}

/// 測っていないもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 面の結び付けと作り。
    Surface,
    /// 画素の形式と透けの扱い。
    Format,
    /// 種類・使い方・選択肢。
    Options,
    /// オブジェクトが答えるか分からない IID。
    Interface,
    /// 文字の並びの描き方。
    Text,
}
