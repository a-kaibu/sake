//! 他の DLL の処理が、GDI の物とウィンドウについて尋ねること。gdi32 と user32 の状態を持つ型が実装する。

use sake_core::end::Case;

use crate::error::WinError;

/// GDI の物の表に、DC のことを尋ねる。
pub trait DeviceContexts {
    /// 物 `handle` は DC か。GDI に無い物なら `None`。
    fn is_dc(&self, handle: u32) -> Option<bool>;
    /// DC `handle` にプログラムが選んでいる切り抜きの長方形 (左・上・右・下)。選んでいなければ `None`。
    fn program_clip(&self, handle: u32) -> Option<Vec<[i64; 4]>>;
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
