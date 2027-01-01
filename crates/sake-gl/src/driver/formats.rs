//! 描く先ごとの画素の形式の選び。

use sake_winapi::step::Halt;

use super::Driver;
use crate::format::Number;
use crate::surface::{self, Aim, Answer, Target};

impl Driver {
    /// 描く先 `target` に選んだ形式。
    #[must_use]
    pub fn chosen(&self, target: Target) -> Option<Number> {
        self.formats.get(&target).copied()
    }

    /// 描く先の形式を選ぶ (SetPixelFormat)。一つの描く先には一度だけ選べる。
    ///
    /// # 契約
    /// - 拒む: 消した DC は測っていない
    /// - 後: 選べたら 1 で、[`Driver::chosen`] がその形式。同じ形式をもう一度選んでも 1。DC でなければ ERROR_INVALID_HANDLE、番号の外は ERROR_INVALID_PARAMETER、違う形式を選んだ後は ERROR_INVALID_PIXEL_FORMAT、ウィンドウに描けない形式は ERROR_INVALID_FLAGS、色のビット数の違うビットマップは ERROR_INVALID_FUNCTION で 0。ビットマップに描けない形式は最後のエラーを変えずに 0 @test(sake::guests pixopen::the_default_host_matches_windows) @test(sake::guests pixfmt::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 扱わない使い方。
    pub fn set(&mut self, aim: Aim, index: u32) -> Result<Answer, Halt> {
        let (answer, settled) = self.seen(aim).settle((index, self.list), surface::listing_error(self.listed)).map_err(super::calls::unmeasured)?;
        self.listed |= matches!(aim, Aim::Live { .. });
        if let Some((target, number)) = settled {
            self.formats.insert(target, number);
        }
        Ok(answer)
    }
}
