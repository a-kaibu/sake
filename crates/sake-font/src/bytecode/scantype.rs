//! SCANCTRL と SCANTYPE の決める、細い所の標本の補い方。

use super::{Machine, Raster};
use crate::cleartype::Dropout;

impl Machine<'_> {
    /// 細い所の標本の補い方。
    ///
    /// # 契約
    /// - 拒む: 大きさの他の条件 (SCANCTRL のビット 9 から 13) か、0 と 1 の他の SCANTYPE なら `None`
    /// - 後: SCANCTRL の条件に合えば SCANTYPE の補い方 (4 は ClearType と灰色の実行、5 は灰色の実行だけ)、合わなければ [`Dropout::Off`] @test(the_scan_control_follows_the_size)
    #[must_use]
    pub const fn dropout(&self) -> Option<Dropout> {
        let (most, conditions) = (self.scan_control & 0xFF, self.scan_control >> 8);
        let on = match conditions {
            0 => false,
            1 => most == 0xFF || self.ppem.tall <= most,
            _ => return None,
        };
        match self.scan_type {
            _ if !on => Some(Dropout::Off),
            0 => Some(Dropout::WithStubs),
            1 => Some(Dropout::WithoutStubs),
            4 if !matches!(self.raster, Raster::Bilevel) => Some(Dropout::SmartWithStubs),
            5 if matches!(self.raster, Raster::Grayscale) => Some(Dropout::SmartWithoutStubs),
            _ => None,
        }
    }
}
