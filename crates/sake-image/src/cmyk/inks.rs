//! インクの値を画素へ直す表。

use super::*;

/// CMYK から色への変換。
#[derive(Clone, Debug, Save)]
pub(crate) struct Inks {
    /// 四成分の入り口の曲線 (256 段ずつ)。
    #[save(1)]
    pub(super) curves: Vec<u16>,
    /// 16^4 の格子の、赤・緑・青。
    #[save(2)]
    pub(super) cube: Vec<[u16; 3]>,
}

impl Inks {
    /// 表を作る。
    ///
    /// # 契約
    /// - 後: 四成分の曲線と 16^4 の格子の色 @test(inks_match_the_measured_colors)
    pub(crate) fn new() -> Inks {
        let tables = Tables::new();
        // 格子の位置の曲線はまっすぐ (9 段に縮めてある)。
        let enter = |at: u64| (at.wrapping_mul(257).wrapping_mul(0x1_0000) / 0xffff).wrapping_mul(8) / 9;
        let mut cube = Vec::with_capacity(1 << 16);
        for node in 0..=u16::MAX {
            let node = [node >> 12, node >> 8 & 15, node >> 4 & 15, node & 15].map(|step| curved(enter, step.wrapping_mul(4369)));
            let xyz = xyz_of_lab(&tables, gridded(tables.to_lab, 9, node, straight));
            cube.push(mixed(xyz, &TO_RGB, |at| at.wrapping_mul(257), |at| word(tables.encode, at)).map(low));
        }
        let mut curves = Vec::with_capacity(tables.inks.len());
        for &value in tables.inks {
            curves.push(u16::from_le_bytes(value));
        }
        Inks { curves, cube }
    }

    /// CMYK の画素の、青・緑・赤・透明度。
    ///
    /// # 契約
    /// - 後: 16 ビットで求めて 257 で割って切り捨てた三色と、255 の透明度 @test(inks_match_the_measured_colors)
    pub(crate) fn pixel(&self, inks: Pixel) -> Pixel {
        let mut places = [0; 4];
        for ((place, ink), curve) in places.iter_mut().zip(inks).zip(self.curves.as_chunks::<256>().0) {
            let bent = curved(|at| usize::try_from(at).ok().and_then(|at| curve.get(at)).copied().map(u64::from).absent(Absent::PastEnd, 0), u16::from_le_bytes([ink, ink]));
            *place = (bent.wrapping_mul(0x1_0000) / 0xffff).wrapping_mul(15) / 16;
        }
        let spot = Spot { cell: places.map(|place| place >> 12), part: places.map(|place| place & 0xfff), one: 0x1000, top: 15 };
        let [red, green, blue] = cubed(&self.cube, spot).map(|total| eighth(settled(total.wrapping_mul(16), linear)));
        [blue, green, red, u8::MAX]
    }
}

/// 色から CMYK への変換。
#[derive(Clone, Debug, Save)]
pub(crate) struct Inking {
    /// 32^3 の格子の、C・M・Y・K。
    #[save(1)]
    pub(super) cube: Vec<[u16; 4]>,
}

impl Inking {
    /// 表を作る。
    ///
    /// # 契約
    /// - 後: 32^3 の格子の CMYK @test(inks_match_the_measured_colors)
    pub(crate) fn new() -> Inking {
        let tables = Tables::new();
        let step = |value: u64| value << 11 | value << 6 | value << 1 | value >> 4;
        let mut cube = Vec::with_capacity(1 << 15);
        for node in 0..1_u64 << 15 {
            let rgb = [step(node >> 10), step(node >> 5 & 31), step(node & 31)];
            let lab = lab_of_xyz(&tables, mixed(rgb, &FROM_RGB, |at| word(tables.decode, at), linear));
            let mut places = [0; 3];
            for ((place, value), start) in places.iter_mut().zip(lab).zip([0_u64, 256, 512]) {
                *place = curved(|at| word(tables.labs, start.wrapping_add(at)), low(value));
            }
            cube.push(gridded(tables.to_ink, 17, places, linear).map(low));
        }
        Inking { cube }
    }

    /// 画素の C・M・Y・K。透明度は見ない。
    ///
    /// # 契約
    /// - 後: 16 ビットで求めて 257 で割って切り捨てた四つの値 @test(inks_match_the_measured_colors)
    pub(crate) fn pixel(&self, [blue, green, red, _]: Pixel) -> Pixel {
        let enter = |at: u64| (at.wrapping_mul(257).wrapping_mul(0x1_0000) / 0xffff).wrapping_mul(31) / 32;
        let places = [red, green, blue].map(|value| curved(enter, u16::from_le_bytes([value, value])));
        let spot = Spot { cell: places.map(|place| place >> 11), part: places.map(|place| place & 0x7ff), one: 0x800, top: 31 };
        cubed(&self.cube, spot).map(|total| {
            let total = total.wrapping_add(total >> 16);
            let total = total.wrapping_sub(total >> 10);
            let (at, part) = (total >> 17, total >> 8 & 0x1ff);
            let shown = straight(at).wrapping_mul(512_u64.wrapping_sub(part)).wrapping_add(straight(at.wrapping_add(1)).wrapping_mul(part)) >> 9;
            eighth(shown)
        })
    }
}

/// 16 ビットの値の上の 8 ビット (257 で割って切り捨てた値)。
///
/// # 契約
/// - 後: 65535 なら 255 @kani(straight_steps_reach_both_ends)
pub(super) const fn eighth(value: u64) -> u8 {
    let [byte, _] = (low(value) / 257).to_le_bytes();
    byte
}
