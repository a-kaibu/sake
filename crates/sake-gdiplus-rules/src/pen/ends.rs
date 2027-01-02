//! ペンの線の端と継ぎ目の形と、尖りの限り (guest/gdippcp.golden、guest/gdipcap.golden)。

use sake_save::Save;
use sake_vector::real::Real;

/// 尖りの限りの初めの値。
const MITER: Real = Real::of(10.0);
/// 形の番号が、線の太さの外へ伸びない 4 つ (平ら・四角・丸・三角)。継ぎ目の 4 つも同じ番号の範囲。
const SHAPES: u32 = 4;

/// ペンの線の端と継ぎ目。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Ends {
    /// 始めの端の形 (`LineCap`)。確かめないので、範囲の外の数もある。
    pub start: u32,
    /// 終わりの端の形。
    pub finish: u32,
    /// 破線の端の形。丸 (2) か三角 (3) か平ら (0)。
    pub dash: u32,
    /// 継ぎ目の形 (`LineJoin`)。確かめない。
    pub join: u32,
    /// 尖りの限り。1 より小さい数は 1 になる。
    pub miter: Real,
    /// 太さを置く側 (`PenAlignment`)。0 は線を中心に、1 は内側。確かめないので、ほかの数もある。
    pub mode: u32,
}

impl Default for Ends {
    fn default() -> Ends {
        Ends::INITIAL
    }
}

impl Ends {
    /// 作ったペンの端と継ぎ目。
    pub const INITIAL: Ends = Ends { start: 0, finish: 0, dash: 0, join: 0, miter: MITER, mode: 0 };

    /// 破線の端の形を `cap` にする。丸と三角のほかは平らになる。
    ///
    /// # 契約
    /// - 後: `dash` だけが変わる @proptest(sake_gdiplus_rules::pen::tests::the_ends_keep_what_is_set)
    pub const fn set_dash(&mut self, cap: u32) {
        self.dash = if cap == 2 || cap == 3 { cap } else { 0 };
    }

    /// 尖りの限りを `limit` にする。1 より小さい数は 1 になり、NaN はそのまま。
    ///
    /// # 契約
    /// - 後: `miter` だけが変わる @proptest(sake_gdiplus_rules::pen::tests::the_ends_keep_what_is_set)
    pub const fn set_miter(&mut self, limit: Real) {
        self.miter = if limit.below(Real::ONE) { Real::ONE } else { limit };
    }

    /// この端と継ぎ目の線を描けるか。一画素の線 (`thin`) は、太さの外へ伸びない形と継ぎ目なら何でも同じ画素になる。
    ///
    /// # 契約
    /// - 後: 中心に置くペンで、初めの値か、一画素の線で形と継ぎ目が 4 より小さければ真 @proptest(sake_gdiplus_rules::pen::tests::the_ends_keep_what_is_set)
    #[must_use]
    pub const fn drawable(&self, thin: bool) -> bool {
        let plain = self.start == 0 && self.finish == 0 && self.join == 0 && self.miter.equals(MITER);
        self.mode == 0 && (plain || thin && self.start < SHAPES && self.finish < SHAPES && self.join < SHAPES)
    }
}
