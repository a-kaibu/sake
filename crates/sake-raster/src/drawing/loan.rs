//! 画素を貸している面。実機の装置は、CPU が面を持つ間の塗りと描画を、持つのをやめた後で行う (guest/d3d9rtlock.golden)。

use std::rc::Rc;

use sake_save::Save;

use super::Drawing;

/// 画素の貸し借り。貸している間の命令は、返された画素の上に塗る。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) enum Loan {
    /// 貸していない。
    #[default]
    Kept,
    /// 貸している。命令は塗らずに溜める。
    Out,
    /// 貸している間に面の全てを塗った。返される画素は残らない。
    Covered,
}

impl Drawing {
    /// 今の画素を貸す。[`Drawing::give_back`] までの命令は塗らずに溜め、返された画素の上に塗る (実機の装置は、CPU が面を
    /// 持つ間の塗りと描画を、持つのをやめた後で行う。guest/d3d9rtlock.golden)。
    ///
    /// # 契約
    /// - 前: 貸していない @caller
    /// - 後: 今の画素 @test(strokes_made_on_a_loan_land_on_the_returned_pixels)
    pub fn lend(&mut self) -> Rc<Vec<u8>> {
        let pixels = self.pixels();
        self.loan = Loan::Out;
        pixels
    }

    /// 貸した画素を `pixels` にして返してもらう。
    ///
    /// # 契約
    /// - 拒む: 長さが面のバイト数でなければ `false` で何も変わらない
    /// - 後: 画素は `pixels` に、貸している間の命令を順に塗ったもの。貸していなければ何も変わらない @test(strokes_made_on_a_loan_land_on_the_returned_pixels)
    #[must_use]
    pub fn give_back(&mut self, pixels: Vec<u8>) -> bool {
        if pixels.len() != self.bytes() {
            return false;
        }
        match core::mem::take(&mut self.loan) {
            Loan::Out => {
                self.base = Rc::new(pixels);
                self.plain = None;
            }
            Loan::Kept | Loan::Covered => {}
        }
        true
    }
}
