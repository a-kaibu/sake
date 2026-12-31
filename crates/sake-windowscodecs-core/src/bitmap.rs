//! IWICBitmap と IWICBitmapLock の状態。

use sake_image::{Format, Palette, Rect, Size};
use sake_save::Save;

use crate::lock::Locks;
use crate::refusal::Refusal;

pub mod calls;
mod reading;
#[cfg(test)]
mod tests;

pub use reading::held_rows;

/// ヒープのブロックに並べた画素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Held {
    /// ブロックの先頭。
    pub at: u32,
    /// 行の幅。
    pub stride: u32,
}

/// ビットマップの画素の在りか。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 自分のブロック。
    Held(Held),
    /// 初めて使うときに全て写す源 (参照を一つ持つ)。
    Pending(u32),
    /// 毎回読む源 (参照を一つ持つ)。
    View(u32),
    /// 共有メモリの見え方の中 (読むだけ)。
    Section {
        /// 画素。
        held: Held,
        /// 見え方の先頭。
        view: u32,
    },
    /// ゲストの作った源を毎回読む (源の参照を一つ持つ)。
    Guest(u32),
}

/// ビットマップ。
#[derive(Clone, Debug, Save)]
pub struct Bitmap {
    /// 大きさ。
    pub size: Size,
    /// 画素の形式。
    pub format: Format,
    /// 横と縦の解像度 (double の小さい桁の語から)。
    pub resolution: [u32; 4],
    /// パレット。
    pub palette: Option<Palette>,
    /// 今の据え付け。
    pub locks: Locks,
    /// 画素の在りか。
    pub pixels: Pixels,
}

impl Bitmap {
    /// 持っている参照。
    ///
    /// # 契約
    /// - 後: 源を持つビットマップならその一つ @test(sake_windowscodecs_core::bitmap::tests::a_bitmap_holds_its_source) @test(sake::guests wicwrap::the_default_host_matches_windows)
    #[must_use]
    pub fn holds(&self) -> Vec<u32> {
        match self.pixels {
            // ゲストの作った源への参照は、Release がゲストを呼んで返す。
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Guest(_) => Vec::new(),
            Pixels::Pending(source) | Pixels::View(source) => vec![source],
        }
    }

    /// ゲストの作った源を毎回読むなら、その源。
    ///
    /// # 契約
    /// - 後: 他の在りかは `None` @test(sake_windowscodecs_core::bitmap::tests::a_bitmap_holds_its_source) @test(sake::guests wicview::the_default_host_matches_windows)
    #[must_use]
    pub const fn guest(&self) -> Option<u32> {
        match self.pixels {
            Pixels::Guest(source) => Some(source),
            Pixels::Held(_) | Pixels::Section { .. } | Pixels::Pending(_) | Pixels::View(_) => None,
        }
    }

    /// CopyPixels ができるか。
    ///
    /// # Errors
    ///
    /// 書く据え付けの間は `AlreadyLocked`。
    ///
    /// # 契約
    /// - 後: 読むだけの据え付けの間もできる @test(sake_windowscodecs_core::bitmap::tests::a_bitmap_holds_its_source) @test(sake::guests wicbitmap::the_default_host_matches_windows)
    pub const fn readable(&self) -> Result<(), Refusal> {
        match self.locks {
            Locks::Free | Locks::Shared(_) => Ok(()),
            Locks::Exclusive => Err(Refusal::AlreadyLocked),
        }
    }
}

/// 据え付け。
#[derive(Clone, Debug, Save)]
pub struct Lock {
    /// 据え付けたビットマップ (参照を一つ持つ)。
    pub bitmap: u32,
    /// 矩形の大きさ。
    pub size: Size,
    /// 画素の形式。
    pub format: Format,
    /// 行の幅。
    pub stride: u32,
    /// 画素の先頭。
    pub at: u32,
    /// 置き場のバイト数。
    pub bytes: u32,
    /// 置き場。
    pub place: Place,
}

impl Lock {
    /// 据え付けたビットマップ。
    ///
    /// # 契約
    /// - 後: 参照を一つ持つポインタ @test(sake_windowscodecs_core::bitmap::tests::a_bitmap_holds_its_source) @test(sake::guests wicbitmap::the_default_host_matches_windows)
    #[must_use]
    pub const fn bitmap(&self) -> u32 {
        self.bitmap
    }
}

/// 据え付けの置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Place {
    /// ビットマップのブロックの中。
    Inside,
    /// 読むだけの写しのブロック。
    Copy,
    /// 外すときにビットマップの矩形へ書き戻すブロック。
    Back(Rect),
}
