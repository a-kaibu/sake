//! 一枚の絵のスライスを読んでマクロブロックを描く。

use sake_num::{Absent, OrAbsent as _};
use crate::Broken;
use crate::bits::Bits;
use crate::block::{Block, Matrices};
use crate::codes::{LONG_JUMP, STUFFING, Tables};
use crate::frame::{Frame, Part};
use crate::motion::{Reach, Vector};

/// 一枚の絵を描いている途中の状態。
pub(super) struct Painter<'a> {
    pub(super) tables: &'a Tables,
    pub(super) types: &'a crate::codes::Table,
    pub(super) matrices: &'a Matrices,
    pub(super) forward: Option<(&'a Frame, Reach)>,
    pub(super) backward: Option<(&'a Frame, Reach)>,
    pub(super) frame: Frame,
    /// 次に描くマクロブロックの番地。前から順に全てを一度ずつ描く。
    pub(super) next: u32,
}

/// スライスの中で前のマクロブロックから引き継ぐもの。
#[derive(Clone, Copy, Debug)]
pub(super) struct Carried {
    /// 量子化の段 (1〜31)。
    pub(super) scale: i16,
    /// 直流の予測 (Y・Cb・Cr)。
    pub(super) dc: [i16; 3],
    pub(super) forward: Vector,
    pub(super) backward: Vector,
    /// 前のマクロブロックが使った向き (B の飛ばしたマクロブロックが引き継ぐ)。
    pub(super) used: (bool, bool),
}

/// マクロブロックの中のブロックの順。
pub(super) const PARTS: [Part; 6] = [
    Part::Luma { right: false, down: false },
    Part::Luma { right: true, down: false },
    Part::Luma { right: false, down: true },
    Part::Luma { right: true, down: true },
    Part::Blue,
    Part::Red,
];

/// 直流の予測の初めの値。
pub(super) const DC_START: [i16; 3] = [128; 3];

impl Painter<'_> {
    /// `row` 行 (1 から) のスライスを描く。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外か、マクロブロックが順に続かなければ [`Broken`]
    /// - 後: スライスの全てのマクロブロックを描く @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Self, u8, &[u8]) -> Result<(), Broken>)]
    pub(super) fn slice(&mut self, row: u8, data: &[u8]) -> Result<(), Broken> {
        let mut bits = Bits::new(data);
        let columns = self.frame.size().columns();
        let mut carried = Carried { scale: read_scale(&mut bits)?, dc: DC_START, forward: Vector::ZERO, backward: Vector::ZERO, used: (false, false) };
        while bits.flag()? {
            bits.skip(8)?;
        }
        // 行の頭の一つ手前から数える。
        let mut previous = u32::from(row).saturating_sub(1).saturating_mul(columns).checked_sub(1);
        let mut first = true;
        loop {
            let step = self.read_step(&mut bits)?;
            let address = previous.map(|previous| previous.checked_add(step)).absent(Absent::Unset, step.checked_sub(1)).ok_or(Broken::Order)?;
            if first {
                // 前のスライスの続きから始まる。スライスの頭では飛ばせない。
                if address != self.next {
                    return Err(Broken::Order);
                }
                first = false;
            } else {
                self.skipped(address, &mut carried)?;
            }
            self.coded(address, &mut bits, &mut carried)?;
            self.next = address.checked_add(1).ok_or(Broken::Order)?;
            previous = Some(address);
            // スライスは 23 個以上の 0 (次の開始符号の頭) で終わる。
            if bits.peek(23) == 0 {
                return Ok(());
            }
        }
    }

    /// 番地の増しを読む (詰め物を飛ばし、逃げの 33 を足す)。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外なら [`Broken`]
    /// - 後: 前のマクロブロックからの番地の増し (1 以上) @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる bits — 読めた所まで進む
    #[flux_rs::spec(fn(&Self, &mut Bits) -> Result<u32, Broken>)]
    pub(super) fn read_step(&self, bits: &mut Bits<'_>) -> Result<u32, Broken> {
        let mut far = 0_u32;
        loop {
            match self.tables.address.read(bits)? {
                STUFFING => {}
                LONG_JUMP => far = far.checked_add(33).ok_or(Broken::Order)?,
                step => return u32::try_from(step).ok().and_then(|step| far.checked_add(step)).ok_or(Broken::Code),
            }
        }
    }

    /// `next` から `address` の手前までの、符号の無いマクロブロックを描く: P は動き 0 の写し、B は前と同じ動き。
    ///
    /// # 契約
    /// - 拒む: 番地が絵の外か、I の絵で飛ばしていれば [`Broken::Order`]
    /// - 後: 飛ばした番地の全てを予測で描き、直流の予測 (P なら動きも) を初めに戻す @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self、carried — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Self, u32, &mut Carried) -> Result<(), Broken>)]
    pub(super) fn skipped(&mut self, address: u32, carried: &mut Carried) -> Result<(), Broken> {
        if address == self.next {
            return Ok(());
        }
        carried.dc = DC_START;
        if self.backward.is_none() {
            carried.forward = Vector::ZERO;
            carried.used = (true, false);
        }
        for skipped in self.next..address {
            self.predict(skipped, carried)?;
        }
        Ok(())
    }

    /// 予測の絵をマクロブロック `address` に描く。
    ///
    /// # 契約
    /// - 拒む: 使う向きの参照が無いか、番地か動きの先が絵の外なら [`Broken`]
    /// - 後: 使う向きの参照から写した絵 (両方なら平均) @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Self, u32, &Carried) -> Result<(), Broken>)]
    pub(super) fn predict(&mut self, address: u32, carried: &Carried) -> Result<(), Broken> {
        let (front, back) = carried.used;
        if front {
            let (source, reach) = self.forward.ok_or(Broken::Order)?;
            self.frame.copy(address, source, carried.forward.halves(reach), false)?;
        }
        if back {
            let (source, reach) = self.backward.ok_or(Broken::Order)?;
            self.frame.copy(address, source, carried.backward.halves(reach), front)?;
        }
        if front || back { Ok(()) } else { Err(Broken::Order) }
    }

    /// 符号のあるマクロブロック `address` を読んで描く。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外か、番地が絵の外なら [`Broken`]
    /// - 後: 予測に係数の逆変換を足した (内だけなら逆変換そのままの) 絵 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 失敗: 変えうる self、bits、carried — 読めた所まで進む
    #[flux_rs::spec(fn(&mut Self, u32, &mut Bits, &mut Carried) -> Result<(), Broken>)]
    pub(super) fn coded(&mut self, address: u32, bits: &mut Bits<'_>, carried: &mut Carried) -> Result<(), Broken> {
        let kind = self.types.read(bits)?;
        let has = |bit: i16| kind & bit != 0;
        let intra = has(1);
        if has(16) {
            carried.scale = read_scale(bits)?;
        }
        if intra {
            carried.forward = Vector::ZERO;
            carried.backward = Vector::ZERO;
            // 内だけのマクロブロックの後の B の飛ばしは仕様が禁じる。
            carried.used = (false, false);
        } else {
            carried.dc = DC_START;
            let two_ways = self.backward.is_some();
            if has(8) {
                let (_, reach) = self.forward.ok_or(Broken::Order)?;
                carried.forward = carried.forward.read(bits, &self.tables.motion, reach)?;
            } else if !two_ways {
                carried.forward = Vector::ZERO;
            }
            if has(4) {
                let (_, reach) = self.backward.ok_or(Broken::Order)?;
                carried.backward = carried.backward.read(bits, &self.tables.motion, reach)?;
            }
            // P で動きの無いマクロブロックは、動き 0 の前からの予測。
            carried.used = (has(8) || !two_ways, has(4));
            self.predict(address, carried)?;
        }
        let pattern = if has(2) {
            self.tables.pattern.read(bits)?
        } else if intra {
            0x3f
        } else {
            0
        };
        let [y, blue, red] = &mut carried.dc;
        let mut mask = 0x20;
        for part in PARTS {
            let coded = pattern & mask != 0;
            mask >>= 1;
            if !coded {
                continue;
            }
            let block = if intra {
                let (sizes, predicted) = match part {
                    Part::Luma { .. } => (&self.tables.size_y, &mut *y),
                    Part::Blue => (&self.tables.size_c, &mut *blue),
                    Part::Red => (&self.tables.size_c, &mut *red),
                };
                Block::intra(bits, self.tables, self.matrices, carried.scale, sizes, predicted)?
            } else {
                Block::difference(bits, self.tables, self.matrices, carried.scale)?
            };
            self.frame.put(address, part, &block.pixels(), !intra)?;
        }
        Ok(())
    }

    /// 全てのマクロブロックを描いた絵。
    ///
    /// # 契約
    /// - 拒む: 描いていないマクロブロックが残っていれば [`Broken::Order`]
    /// - 後: 描いた絵 @test(a_stream_decodes_to_the_measured_pictures)
    pub(super) fn finish(self) -> Result<Frame, Broken> {
        if self.next == self.frame.size().macroblocks() { Ok(self.frame) } else { Err(Broken::Order) }
    }
}

/// 量子化の段 (5 ビット、0 は禁じられた値) を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、0 なら [`Broken::Header`]
/// - 後: 1〜31 @test(a_stream_decodes_to_the_measured_pictures)
/// - 失敗: 変えうる bits — 読めた所まで進む
#[flux_rs::spec(fn(&mut Bits) -> Result<i16, Broken>)]
pub(super) fn read_scale(bits: &mut Bits<'_>) -> Result<i16, Broken> {
    match bits.take(5)? {
        0 => Err(Broken::Header),
        scale => i16::try_from(scale).map_err(|_| Broken::Header),
    }
}
