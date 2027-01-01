//! 他の DLL の処理が、GDI の物とウィンドウについて尋ねること。gdi32 と user32 の状態を持つ型が実装する。

use sake_core::end::Case;

use crate::error::WinError;

/// DC に選んであるフォントの LOGFONT。
pub struct ChosenFont {
    /// LOGFONTA の 60 バイト。
    pub logfont: [u8; 60],
    /// W の関数が書いた名前。A の関数で作ったフォントは `None` で、名前は `logfont` のバイト。
    pub wide_face: Option<Vec<u16>>,
    /// 論理の単位と装置の画素が同じ (MM_TEXT で世界の変換が単位)。
    pub plain: bool,
}

/// GDI の物の表に、DC のことを尋ねる。
pub trait DeviceContexts {
    /// 物 `handle` は DC か。GDI に無い物なら `None`。
    fn is_dc(&self, handle: u32) -> Option<bool>;
    /// DC `handle` にプログラムが選んでいる切り抜きの長方形 (左・上・右・下)。選んでいなければ `None`。
    fn program_clip(&self, handle: u32) -> Option<Vec<[i64; 4]>>;
    /// DC `handle` に選んであるフォント。DC でなければ `None`。
    fn chosen_font(&self, handle: u32) -> Option<ChosenFont>;
}

/// ウィンドウの表に、ウィンドウがあるかを尋ねる。
pub trait Windowing {
    /// ウィンドウ `handle` があれば `None`、無ければ、使った関数の最後のエラー。
    ///
    /// # Errors
    ///
    /// 表に無くても Windows では本当のウィンドウである番号は、扱わない使い方。
    fn absence(&self, handle: u32) -> Result<Option<WinError>, Case>;
}
