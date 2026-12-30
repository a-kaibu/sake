//! 呼び出しと分岐の他の一つの命令の働き。引数の順と丸めは FreeType の ttinterp.c (版 35、白黒) と同じ結果になる。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::floor_div;

use super::op::{Adjust, Carry, Device, Direct, Op, Put, Setting, Side, Stack, Stacked, Which};
use super::round::Round;
use super::vector::{UNIT, Vector, muldiv};
use super::{Axis, Knot, Machine, ONE, PIXEL, Pair, Raster, State, Zone, between, scaled};
use crate::cleartype::{Over, nearest};
mod access;
mod measure;
mod calculate;
use calculate::Delta;
mod state;
mod moves;
mod align;

/// [`Machine::fdot`] の下限。これより小さい内積は 1 とする (FreeType)。
const SHALLOWEST: i64 = 0x400;

impl Machine<'_> {
    /// 自由の向きと射影の向きの内積 (2.14)。小さすぎれば 1。
    fn fdot(&self) -> Option<i64> {
        let (free, onto) = (self.state.freedom, self.state.projection);
        let dot = floor_div(free.x.checked_mul(onto.x)?.checked_add(free.y.checked_mul(onto.y)?)?, UNIT);
        Some(if dot.checked_abs()? < SHALLOWEST { UNIT } else { dot })
    }

    /// 一つの命令の働き。呼び出しと分岐と積む命令は [`Machine::run`] が行う。
    ///
    /// # 契約
    /// - 拒む: 値の足りない命令か、無い番号か、溢れがあれば `None`
    /// - 後: OpenType の仕様の命令の働き @test(the_hinted_outline_is_that_of_freetype)
    #[flux_rs::spec(fn(&mut Self, Op) -> Option<()>)]
    pub(super) fn step(&mut self, op: Op) -> Option<()> {
        match op {
            // 呼び出しと分岐と積む命令は run が行う。
            Op::Flow(_) => None,
            Op::Direct(direct) => self.direct(direct),
            Op::Setting(setting) => self.set_state(setting),
            Op::Stack(stack) => self.calculate(stack),
            Op::Device(device) => self.consult(device),
            Op::Put(put) => self.put(put),
            Op::Carry(carry) => self.carry(carry),
            Op::Adjust(adjust) => self.adjust(adjust),
        }
    }
}

impl Machine<'_> {
    /// SPVTL などの向き: `one` から `two` へではなく `two` から `one` への向き。二点が同じなら横。`turned` は反時計回りに直角。
    fn line(&self, one: Pair<i64>, two: Pair<i64>, turned: bool) -> Option<Vector> {
        let (mut wide, mut tall) = (one.wide.checked_sub(two.wide)?, one.tall.checked_sub(two.tall)?);
        if wide == 0 && tall == 0 {
            return Some(Vector::X);
        }
        if turned {
            (wide, tall) = (tall.checked_neg()?, wide);
        }
        self.unit(wide, tall)
    }
}
