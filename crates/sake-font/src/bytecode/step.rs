//! 呼び出しと分岐の他の一つの命令の働き。引数の順と丸めは FreeType の ttinterp.c (版 35、白黒) と同じ結果になる。

use sake_num::{Absent, OrAbsent as _};
use sake_raster::division::floor_div;

use super::op::{Adjust, Carry, Device, Direct, Op, Put, Setting, Side, Stack, Stacked, Which};
use super::round::Round;
use super::vector::{UNIT, Vector, muldiv};
use super::{Axis, Knot, Machine, ONE, PIXEL, Pair, Raster, State, Zone, between, scaled};
use crate::cleartype::{Over, nearest};

/// DELTA 命令が動かすもの: 点 (DELTAP) か CVT の値 (DELTAC)。
#[derive(Clone, Copy)]
enum Delta {
    Point,
    Control,
}

/// GETINFO の版: Windows の白黒の描画の版。
const RASTERIZER: i64 = 35;
/// GETINFO の版: Windows の ClearType の描画の版。
const CLEARTYPE_RASTERIZER: i64 = 40;
/// GETINFO の答えの、ClearType が働くビット。
const CLEARTYPE_ENABLED: i64 = 1 << 13;
/// GETINFO の答えの、白黒の描画の送り幅に合わせるビット。
const COMPATIBLE_WIDTHS: i64 = 1 << 14;
/// [`Machine::fdot`] の下限。これより小さい内積は 1 とする (FreeType)。
const SHALLOWEST: i64 = 0x400;

impl Machine<'_> {
    /// 積んだ値を一つ下ろす。
    #[flux_rs::spec(fn(&mut Self) -> Option<i64>)]
    pub(super) fn pop(&mut self) -> Option<i64> {
        self.stack.pop()
    }

    /// 積んだ番号を一つ下ろす。
    #[flux_rs::spec(fn(&mut Self) -> Option<usize>)]
    fn index(&mut self) -> Option<usize> {
        usize::try_from(self.pop()?).ok()
    }

    /// 区域の番号を一つ下ろす。
    fn zone(&mut self) -> Option<Zone> {
        match self.pop()? {
            0 => Some(Zone::Twilight),
            1 => Some(Zone::Glyph),
            _ => None,
        }
    }

    /// 区域 `zone` の点の並び。
    fn points(&self, zone: Zone) -> &[Knot] {
        match zone {
            Zone::Twilight => &self.twilight,
            Zone::Glyph => &self.knots,
        }
    }

    /// 区域 `zone` の点の並びの場所。
    fn points_mut(&mut self, zone: Zone) -> &mut [Knot] {
        match zone {
            Zone::Twilight => &mut self.twilight,
            Zone::Glyph => &mut self.knots,
        }
    }

    /// 区域 zp`side` の点 `point`。
    pub(super) fn knot(&self, side: usize, point: usize) -> Option<Knot> {
        self.points(*self.state.zones.get(side)?).get(point).copied()
    }

    /// 区域 zp`side` の点 `point` の場所。
    fn knot_mut(&mut self, side: usize, point: usize) -> Option<&mut Knot> {
        let zone = *self.state.zones.get(side)?;
        self.points_mut(zone).get_mut(point)
    }

    /// 基準の点 rp`which`。
    fn reference(&self, which: usize) -> Option<usize> {
        self.state.references.get(which).copied()
    }

    /// 自由の向きと射影の向きの内積 (2.14)。小さすぎれば 1。
    fn fdot(&self) -> Option<i64> {
        let (free, onto) = (self.state.freedom, self.state.projection);
        let dot = floor_div(free.x.checked_mul(onto.x)?.checked_add(free.y.checked_mul(onto.y)?)?, UNIT);
        Some(if dot.checked_abs()? < SHALLOWEST { UNIT } else { dot })
    }

    /// 差 (`dx`, `dy`) の向き `onto` への射影。
    fn project(&self, onto: Vector, dx: i64, dy: i64) -> Option<i64> {
        match self.raster {
            Raster::Bilevel => onto.project(dx, dy),
            Raster::ClearType(_) | Raster::Natural => onto.project_by_parts(dx, dy),
        }
    }

    /// 差 (`dx`, `dy`) の向きの単位の向き。
    fn unit(&self, dx: i64, dy: i64) -> Option<Vector> {
        match self.raster {
            Raster::Bilevel => Vector::normalized(dx, dy),
            Raster::ClearType(_) | Raster::Natural => Vector::nearest_unit(dx, dy),
        }
    }

    /// 射影の向きの距離 `distance` だけ動くための、自由の向きの動き。
    fn displacement(&self, distance: i64) -> Option<Pair<i64>> {
        let dot = self.fdot()?;
        let (free, across) = (self.state.freedom, self.state.freedom.x);
        // ClearType の字で、自由の向きが射影の向きと違う斜めの動きは、横の大きさを 1 小さくするのが逆向きのときになる。
        if self.glyph.is_some() && distance != 0 && across != dot && free != self.state.projection {
            let wide = if across == 0 {
                0
            } else {
                let moved = muldiv(distance, across, dot)?;
                if (distance < 0) == (across < 0) { moved } else { moved.checked_sub(moved.signum())? }
            };
            let tall = if free.y == 0 { 0 } else { muldiv(distance, free.y, dot)? };
            return Some(Pair { wide, tall });
        }
        let along = |part: i64| if part == 0 { Some(0) } else { muldiv(distance, part, dot) };
        Some(Pair { wide: along(self.state.freedom.x)?, tall: along(self.state.freedom.y)? })
    }

    /// 区域 zp`side` の点 `point` の今の座標を `by` だけ動かし、自由の向きの軸に触った印を付ける。
    fn shift(&mut self, side: usize, point: usize, by: Pair<i64>) -> Option<()> {
        let free = self.state.freedom;
        let knot = self.knot_mut(side, point)?;
        knot.now.wide = knot.now.wide.checked_add(by.wide)?;
        knot.now.tall = knot.now.tall.checked_add(by.tall)?;
        knot.touched.wide |= free.x != 0;
        knot.touched.tall |= free.y != 0;
        Some(())
    }

    /// 区域 zp`side` の点 `point` を、射影の向きの座標が `distance` 増えるように動かす。
    #[flux_rs::spec(fn(&mut Self, usize, usize, i64) -> Option<()>)]
    fn travel(&mut self, side: usize, point: usize, distance: i64) -> Option<()> {
        let by = self.displacement(distance)?;
        self.shift(side, point, by)
    }

    /// 区域 zp`side` の点 `point` の元の座標を、射影の向きの座標が `distance` 増えるように動かす (影の区域の点を置く)。
    #[flux_rs::spec(fn(&mut Self, usize, usize, i64) -> Option<()>)]
    fn travel_original(&mut self, side: usize, point: usize, distance: i64) -> Option<()> {
        let by = self.displacement(distance)?;
        let knot = self.knot_mut(side, point)?;
        knot.first.wide = knot.first.wide.checked_add(by.wide)?;
        knot.first.tall = knot.first.tall.checked_add(by.tall)?;
        Some(())
    }

    /// `to` - `from` の射影。
    fn apart(&self, onto: Vector, to: Pair<i64>, from: Pair<i64>) -> Option<i64> {
        self.project(onto, to.wide.checked_sub(from.wide)?, to.tall.checked_sub(from.tall)?)
    }

    /// 二点の今の座標の、射影の向きの距離。
    fn now_apart(&self, to: Knot, from: Knot) -> Option<i64> {
        self.apart(self.state.projection, to.now, from.now)
    }

    /// 二点の元の輪郭の、dual の向きの距離。字の区域の点は em の単位の差に大きさを掛けて測る。
    fn original_apart(&self, to: Knot, from: Knot, twilight: bool) -> Option<i64> {
        let dual = self.state.dual;
        if twilight || self.composite {
            return self.apart(dual, to.first, from.first);
        }
        let (dx, dy) = (to.units.wide.checked_sub(from.units.wide)?, to.units.tall.checked_sub(from.units.tall)?);
        if self.ppem.wide == self.ppem.tall {
            return scaled(self.project(dual, dx, dy)?, self.ppem.wide.checked_mul(PIXEL)?, self.upm);
        }
        let by = |units: i64, ppem: i64| scaled(units, ppem.checked_mul(PIXEL)?, self.upm);
        self.project(dual, by(dx, self.ppem.wide)?, by(dy, self.ppem.tall)?)
    }

    /// zp`one` か zp`two` が影の区域か。
    fn shadowed(&self, one: usize, two: usize) -> Option<bool> {
        Some(*self.state.zones.get(one)? == Zone::Twilight || *self.state.zones.get(two)? == Zone::Twilight)
    }

    /// 射影の向きの大きさの、大きい方の大きさに対する比 (16.16)。
    fn stretch(&self) -> Option<i64> {
        let onto = self.state.projection;
        if onto.y == 0 {
            return Some(self.ratio.wide);
        }
        if onto.x == 0 || self.ratio.wide == self.ratio.tall {
            return Some(self.ratio.tall);
        }
        let part = |ratio: i64, component: i64| muldiv(ratio, component, UNIT);
        let (wide, tall) = (part(self.ratio.wide, onto.x)?, part(self.ratio.tall, onto.y)?);
        let squares = wide.checked_mul(wide)?.checked_add(tall.checked_mul(tall)?)?;
        i64::try_from(squares.unsigned_abs().isqrt()).ok()
    }

    /// 射影の向きの em の画素の数。
    fn pixels_per_em(&self) -> Option<i64> {
        let largest = self.ppem.wide.max(self.ppem.tall);
        muldiv(largest, self.stretch()?, ONE)
    }

    /// CVT の番号 `index` の値を、射影の向きの大きさで。
    fn control_value(&self, index: usize) -> Option<i64> {
        Some(nearest(self.controls.get(index)?.checked_mul(self.stretch()?)?, Over(ONE)))
    }

    /// CVT の番号 `index` に、射影の向きの大きさの値 `value` を書く。
    #[flux_rs::spec(fn(&mut Self, usize, i64) -> Option<()>)]
    fn write_control(&mut self, index: usize, value: i64) -> Option<()> {
        let stretch = self.stretch()?;
        *self.controls.get_mut(index)? = scaled(value, ONE, stretch)?;
        Some(())
    }

    /// em の単位の長さに大きい方の大きさを掛けた長さ (CVT の単位)。
    fn largest_length(&self, units: i64) -> Option<i64> {
        scaled(units, self.ppem.wide.max(self.ppem.tall).checked_mul(PIXEL)?, self.upm)
    }

    /// 一本の幅に寄せる。
    fn single_width(&self, distance: i64) -> Option<i64> {
        let State { single, single_cut_in, .. } = self.state;
        if single_cut_in > 0 && distance.checked_sub(single)?.checked_abs()? < single_cut_in {
            return if distance >= 0 { Some(single) } else { single.checked_neg() };
        }
        Some(distance)
    }

    /// SLOOP の回数を下ろして 1 に戻す。
    const fn repeats(&mut self) -> i64 {
        std::mem::replace(&mut self.state.repeats, 1)
    }

    /// SHP・SHC・SHZ の基準の点の動き: 区域と番号と、射影の向きの動きを自由の向きにした値。
    fn reference_shift(&self, first: bool) -> Option<(Zone, usize, Pair<i64>)> {
        let (side, which) = if first { (0, 1) } else { (1, 2) };
        let point = self.reference(which)?;
        let knot = self.knot(side, point)?;
        let moved = self.apart(self.state.projection, knot.now, knot.first)?;
        Some((*self.state.zones.get(side)?, point, self.displacement(moved)?))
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

    /// 向きを決める命令。
    #[flux_rs::spec(fn(&mut Self, Direct) -> Option<()>)]
    fn direct(&mut self, op: Direct) -> Option<()> {
        match op {
            Direct::Axes(which, axis) => {
                if let Some(glyph) = self.glyph.as_mut() {
                    glyph.line = None;
                }
                self.turn(
                    which,
                    match axis {
                        Axis::X => Vector::X,
                        Axis::Y => Vector::Y,
                    },
                );
            }
            Direct::Line { which, turned } => {
                let (one, two) = self.line_ends()?;
                let vector = self.line(one.now, two.now, turned)?;
                self.turn(which, vector);
            }
            Direct::DualLine { turned } => {
                let (one, two) = self.line_ends()?;
                self.state.dual = self.line(one.first, two.first, turned)?;
                self.state.projection = self.line(one.now, two.now, turned)?;
            }
            Direct::FromStack(which) => {
                let (tall, wide) = (self.pop()?, self.pop()?);
                let short = |value: i64| i64::from(i16::from_be_bytes([value.to_le_bytes()[1], value.to_le_bytes()[0]]));
                if let Some(vector) = self.unit(short(wide), short(tall)) {
                    self.turn(which, vector);
                }
            }
            Direct::ToStack { freedom } => {
                let vector = if freedom { self.state.freedom } else { self.state.projection };
                self.stack.extend([vector.x, vector.y]);
            }
            Direct::FreedomFromProjection => self.state.freedom = self.state.projection,
        }
        Some(())
    }

    /// SPVTL・SFVTL・SDPVTL の二点: 下ろした番号の zp1 の点と zp2 の点。
    fn line_ends(&mut self) -> Option<(Knot, Knot)> {
        let (top, below) = (self.index()?, self.index()?);
        if let Some(glyph) = self.glyph.as_mut() {
            glyph.line = Some((below, top));
        }
        Some((self.knot(1, below)?, self.knot(2, top)?))
    }

    /// 向き `vector` を `which` の向きにする。
    #[flux_rs::spec(fn(&mut Self, Which, Vector))]
    const fn turn(&mut self, which: Which, vector: Vector) {
        match which {
            Which::Both => {
                self.state.projection = vector;
                self.state.freedom = vector;
                self.state.dual = vector;
            }
            Which::Projection => {
                self.state.projection = vector;
                self.state.dual = vector;
            }
            Which::Freedom => self.state.freedom = vector,
        }
    }

    /// 状態の値を決める命令。
    #[flux_rs::spec(fn(&mut Self, Setting) -> Option<()>)]
    fn set_state(&mut self, op: Setting) -> Option<()> {
        match op {
            Setting::Reference(which) => {
                let point = self.index()?;
                *self.state.references.get_mut(which)? = point;
            }
            Setting::Zone(side) => {
                let zone = self.zone()?;
                let [zero, one, two] = &mut self.state.zones;
                *match side {
                    Side::Zero => zero,
                    Side::One => one,
                    Side::Two => two,
                } = zone;
            }
            Setting::Zones => {
                let zone = self.zone()?;
                self.state.zones = [zone; 3];
            }
            Setting::Loop => {
                let count = self.pop()?;
                (count > 0).then_some(())?;
                self.state.repeats = count.min(0xFFFF);
            }
            Setting::Rounding(round) => self.state.round = round,
            Setting::SuperRounding { slanted } => self.state.round = Round::superior(self.pop()?, slanted),
            Setting::MinimumDistance => self.state.minimum = self.pop()?,
            Setting::CutIn => self.state.cut_in = self.pop()?,
            Setting::SingleWidthCutIn => self.state.single_cut_in = self.pop()?,
            Setting::SingleWidth => {
                let units = self.pop()?;
                self.state.single = self.largest_length(units)?;
            }
            Setting::AutoFlip(on) => self.state.auto_flip = on,
            Setting::DeltaBase => self.state.delta_base = self.pop()?,
            Setting::DeltaShift => {
                let shift = self.pop()?;
                (0..=6).contains(&shift).then_some(())?;
                self.state.delta_shift = shift;
            }
        }
        Some(())
    }

    /// 積んだ値だけを扱う命令。
    #[flux_rs::spec(fn(&mut Self, Stack) -> Option<()>)]
    fn calculate(&mut self, op: Stack) -> Option<()> {
        match op {
            Stack::Copy => {
                let top = *self.stack.last()?;
                self.stack.push(top);
            }
            Stack::Drop => {
                self.pop()?;
            }
            Stack::Clear => self.stack.clear(),
            Stack::Swap => {
                let (b, a) = (self.pop()?, self.pop()?);
                self.stack.extend([b, a]);
            }
            Stack::Depth => {
                let depth = i64::try_from(self.stack.len()).ok()?;
                self.stack.push(depth);
            }
            Stack::CopyIndexed => {
                let from_top = self.index()?;
                let value = *self.stack.get(self.stack.len().checked_sub(from_top)?)?;
                self.stack.push(value);
            }
            Stack::MoveIndexed => {
                let from_top = self.index()?;
                let at = self.stack.len().checked_sub(from_top)?;
                (at < self.stack.len()).then_some(())?;
                let value = self.stack.remove(at);
                self.stack.push(value);
            }
            Stack::Roll => {
                let (c, b, a) = (self.pop()?, self.pop()?, self.pop()?);
                self.stack.extend([b, c, a]);
            }
            Stack::Binary(binary) => {
                let (top, below) = (self.pop()?, self.pop()?);
                self.stack.push(binary.of(Stacked { below, top })?);
            }
            Stack::Unary(unary) => {
                let a = self.pop()?;
                self.stack.push(unary.of(a)?);
            }
            Stack::Parity { odd } => {
                let popped = self.pop()?;
                let value = self.rounded(popped)?;
                let rounded_odd = value.rem_euclid(128) == PIXEL;
                let even = value.rem_euclid(128) == 0;
                self.stack.push(i64::from(if odd { rounded_odd } else { even }));
            }
            Stack::RoundValue => {
                let popped = self.pop()?;
                let value = self.rounded(popped)?;
                self.stack.push(value);
            }
        }
        Some(())
    }

    /// 記憶域・CVT・大きさ・描き方を扱う命令。
    #[flux_rs::spec(fn(&mut Self, Device) -> Option<()>)]
    fn consult(&mut self, op: Device) -> Option<()> {
        match op {
            Device::WriteStorage => {
                let (value, at) = (self.pop()?, self.index()?);
                *self.storage.get_mut(at)? = value;
            }
            Device::ReadStorage => {
                let at = self.index()?;
                let stored = *self.storage.get(at)?;
                let value = if self.reads_zero(at) { 0 } else { stored };
                self.stack.push(value);
            }
            Device::WriteControl => {
                let (value, at) = (self.pop()?, self.index()?);
                self.write_control(at, value)?;
            }
            Device::WriteControlUnits => {
                let (units, at) = (self.pop()?, self.index()?);
                let value = self.largest_length(units)?;
                *self.controls.get_mut(at)? = value;
            }
            Device::ReadControl => {
                let at = self.index()?;
                let value = self.control_value(at)?;
                self.stack.push(value);
            }
            Device::PixelsPerEm | Device::PointSize => {
                let pixels = self.pixels_per_em()?;
                self.stack.push(pixels);
            }
            Device::DeltaControl { step } => self.delta(step, Delta::Control)?,
            Device::ScanControl => self.scan_control = self.pop()?,
            Device::ScanType => self.scan_type = self.pop()?,
            Device::InstructionControl => {
                let (selector, value) = (self.pop()?, self.pop()?);
                let flag = match selector {
                    1 => 1,
                    2 => 2,
                    3 => 4,
                    _ => return None,
                };
                (value == 0 || value == flag || selector == 1).then_some(())?;
                self.control = if value == 0 { self.control & !flag } else { self.control | flag };
            }
            Device::Information => {
                let asked = self.pop()?;
                let stretched = if asked & 4 != 0 && self.ppem.wide != self.ppem.tall { 1 << 9 } else { 0 };
                let answer = match self.raster {
                    Raster::Bilevel => if asked & 1 == 0 { 0 } else { RASTERIZER },
                    Raster::ClearType(_) | Raster::Natural => {
                        let version = if asked & 1 == 0 { 0 } else { CLEARTYPE_RASTERIZER };
                        let enabled = if asked & 64 != 0 { CLEARTYPE_ENABLED } else { 0 };
                        let compatible = if asked & 128 != 0 && self.raster != Raster::Natural { COMPATIBLE_WIDTHS } else { 0 };
                        version | enabled | compatible
                    }
                };
                self.stack.push(answer | stretched);
            }
        }
        Some(())
    }

    /// DELTAP と DELTAC: 組の数を下ろし、射影の向きの大きさに当たる組だけ `target` の番号の値か点を動かす。
    #[flux_rs::spec(fn(&mut Self, i64, Delta) -> Option<()>)]
    fn delta(&mut self, step: i64, target: Delta) -> Option<()> {
        let count = self.pop()?;
        for _ in 0..count {
            self.left = self.left.checked_sub(1)?;
            let (at, packed) = (self.index()?, self.pop()?);
            let ppem = ((packed & 0xF0) >> 4).checked_add(step)?.checked_add(self.state.delta_base)?;
            if self.pixels_per_em()? == ppem {
                let steps = (packed & 0xF).checked_sub(8)?;
                let steps = if steps >= 0 { steps.checked_add(1)? } else { steps };
                let unit = 64_i64.checked_shr(u32::try_from(self.state.delta_shift).ok()?)?;
                let by = steps.checked_mul(unit)?;
                match target {
                    Delta::Point => {
                        if self.nudges(at)? {
                            self.travel(0, at, by)?;
                        }
                    }
                    Delta::Control => {
                        let value = self.control_value(at)?.checked_add(by)?;
                        self.write_control(at, value)?;
                    }
                }
            }
        }
        Some(())
    }

    /// MDRP: 下ろした点を、基準の点 0 から元の輪郭の距離 (丸めと最小の距離を `flags` で選ぶ) の所へ動かす。
    #[flux_rs::spec(fn(&mut Self, u8) -> Option<()>)]
    fn move_direct(&mut self, flags: u8) -> Option<()> {
        let point = self.index()?;
        let base = self.reference(0)?;
        let (from, knot) = (self.knot(0, base)?, self.knot(1, point)?);
        let original = self.single_width(self.original_apart(knot, from, self.shadowed(0, 1)?)?)?;
        let distance = self.bounded(original, original, flags)?;
        let now = self.now_apart(knot, from)?;
        self.travel(1, point, distance.checked_sub(now)?)?;
        if self.subpixel_across() {
            self.along(base, point)?;
        }
        self.follow(base, point, flags);
        Some(())
    }

    /// MDRP と MIRP の丸めと最小の距離。`sign` は最小の距離の向きを決める元の距離。
    fn bounded(&self, distance: i64, sign: i64, flags: u8) -> Option<i64> {
        let mut distance = if flags & 0x04 == 0 { distance } else { self.rounded(distance)? };
        if flags & 0x08 != 0 {
            let minimum = self.minimum();
            if sign >= 0 {
                distance = distance.max(minimum);
            } else {
                distance = distance.min(minimum.checked_neg()?);
            }
        }
        Some(distance)
    }

    /// MDRP・MIRP の後の基準の点。
    #[flux_rs::spec(fn(&mut Self, usize, usize, u8))]
    const fn follow(&mut self, base: usize, point: usize, flags: u8) {
        self.state.references = [if flags & 0x10 == 0 { base } else { point }, base, point];
    }

    /// MIRP: 下ろした点を、基準の点 0 から CVT の距離の所へ動かす。
    #[flux_rs::spec(fn(&mut Self, u8) -> Option<()>)]
    fn move_indirect(&mut self, flags: u8) -> Option<()> {
        let (entry, point) = (self.pop()?, self.index()?);
        // CVT の番号 -1 は値 0 (FreeType)。
        let value = if entry == -1 { 0 } else { self.control_value(usize::try_from(entry).ok()?)? };
        let mut value = self.single_width(value)?;
        let base = self.reference(0)?;
        let from = self.knot(0, base)?;
        if *self.state.zones.get(1)? == Zone::Twilight {
            let free = self.state.freedom;
            let knot = self.knot_mut(1, point)?;
            knot.first = Pair { wide: from.first.wide.checked_add(muldiv(value, free.x, UNIT)?)?, tall: from.first.tall.checked_add(muldiv(value, free.y, UNIT)?)? };
            knot.now = knot.first;
        }
        let knot = self.knot(1, point)?;
        let original = self.apart(self.state.dual, knot.first, from.first)?;
        let now = self.now_apart(knot, from)?;
        if self.state.auto_flip && (original < 0) != (value < 0) {
            value = value.checked_neg()?;
        }
        // ClearType の横の実行では、丸めない MIRP も CVT に寄せる幅の上限を見る。
        if (flags & 0x04 != 0 || self.subpixel_across()) && value.checked_sub(original)?.checked_abs()? > self.cut_in() {
            value = original;
        }
        let distance = self.bounded(value, original, flags)?;
        self.travel(1, point, distance.checked_sub(now)?)?;
        if self.subpixel_across() {
            let thick = self.is_thick(base, point, flags & 3)?;
            self.link(base, point, thick)?;
        }
        self.follow(base, point, flags);
        Some(())
    }

    /// 点を決まった所へ置く命令。
    #[flux_rs::spec(fn(&mut Self, Put) -> Option<()>)]
    fn put(&mut self, op: Put) -> Option<()> {
        match op {
            Put::MoveDirect(flags) => self.move_direct(flags)?,
            Put::MoveIndirect(flags) => self.move_indirect(flags)?,
            Put::MoveDirectAbsolute { rounded } => {
                let point = self.index()?;
                let distance = if rounded {
                    let knot = self.knot(0, point)?;
                    let now = self.project(self.state.projection, knot.now.wide, knot.now.tall)?;
                    self.rounded(now)?.checked_sub(now)?
                } else {
                    0
                };
                self.travel(0, point, distance)?;
                *self.state.references.get_mut(0)? = point;
                *self.state.references.get_mut(1)? = point;
            }
            Put::MoveIndirectAbsolute { rounded } => {
                let (entry, point) = (self.index()?, self.index()?);
                let mut distance = self.control_value(entry)?;
                if *self.state.zones.first()? == Zone::Twilight {
                    let free = self.state.freedom;
                    let knot = self.knot_mut(0, point)?;
                    knot.first = Pair { wide: muldiv(distance, free.x, UNIT)?, tall: muldiv(distance, free.y, UNIT)? };
                    knot.now = knot.first;
                }
                let knot = self.knot(0, point)?;
                let now = self.project(self.state.projection, knot.now.wide, knot.now.tall)?;
                if rounded {
                    if distance.checked_sub(now)?.checked_abs()? > self.cut_in() {
                        distance = now;
                    }
                    distance = self.rounded(distance)?;
                }
                self.travel(0, point, distance.checked_sub(now)?)?;
                *self.state.references.get_mut(0)? = point;
                *self.state.references.get_mut(1)? = point;
            }
            Put::MoveStack { set } => {
                let (distance, point) = (self.pop()?, self.index()?);
                let base = self.reference(0)?;
                if *self.state.zones.get(1)? == Zone::Twilight {
                    let origin = self.knot(0, base)?.first;
                    self.knot_mut(1, point)?.first = origin;
                    self.travel_original(1, point, distance)?;
                    let knot = self.knot_mut(1, point)?;
                    knot.now = knot.first;
                }
                let now = self.now_apart(self.knot(1, point)?, self.knot(0, base)?)?;
                self.travel(1, point, distance.checked_sub(now)?)?;
                if self.subpixel_across() {
                    let thick = self.is_thick(base, point, 0)?;
                    self.link(base, point, thick)?;
                }
                self.follow(base, point, if set { 0x10 } else { 0 });
            }
            Put::AlignReference => {
                let base = self.reference(0)?;
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    let now = self.now_apart(self.knot(1, point)?, self.knot(0, base)?)?;
                    self.travel(1, point, now.checked_neg()?)?;
                    if self.subpixel_across() {
                        self.along(base, point)?;
                    }
                }
            }
            Put::AlignPoints => {
                let (two, one) = (self.index()?, self.index()?);
                let half = self.now_apart(self.knot(0, two)?, self.knot(1, one)?)? / 2;
                self.travel(1, one, half)?;
                self.travel(0, two, half.checked_neg()?)?;
            }
            Put::Intersect => self.intersect()?,
            Put::SetCoordinate => {
                let (value, point) = (self.pop()?, self.index()?);
                let knot = self.knot(2, point)?;
                let now = self.project(self.state.projection, knot.now.wide, knot.now.tall)?;
                self.travel(2, point, value.checked_sub(now)?)?;
                if *self.state.zones.get(2)? == Zone::Twilight {
                    let knot = self.knot_mut(2, point)?;
                    knot.first = knot.now;
                }
            }
        }
        Some(())
    }

    /// ISECT: 二つの線の交点に点を置く。線がほぼ平行なら四つの端の真ん中。
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    fn intersect(&mut self) -> Option<()> {
        let (b_end, b_start, a_end, a_start, point) = (self.index()?, self.index()?, self.index()?, self.index()?, self.index()?);
        let (a0, a1) = (self.knot(1, a_start)?.now, self.knot(1, a_end)?.now);
        let (b0, b1) = (self.knot(0, b_start)?.now, self.knot(0, b_end)?.now);
        let less = |to: i64, from: i64| to.checked_sub(from);
        let (dax, day) = (less(a1.wide, a0.wide)?, less(a1.tall, a0.tall)?);
        let (dbx, dby) = (less(b1.wide, b0.wide)?, less(b1.tall, b0.tall)?);
        let (dx, dy) = (less(b0.wide, a0.wide)?, less(b0.tall, a0.tall)?);
        let sum = |x: i64, y: i64, u: i64, v: i64| muldiv(x, y, 64)?.checked_add(muldiv(u, v, 64)?);
        let cross = sum(dax, dby.checked_neg()?, day, dbx)?;
        let dot = sum(dax, dbx, day, dby)?;
        let meet = if cross.checked_abs()?.checked_mul(19)? >= dot.checked_abs()? && cross != 0 {
            let along = sum(dx, dby.checked_neg()?, dy, dbx)?;
            Pair { wide: a0.wide.checked_add(muldiv(along, dax, cross)?)?, tall: a0.tall.checked_add(muldiv(along, day, cross)?)? }
        } else {
            let middle = |p: i64, q: i64, r: i64, s: i64| Some(p.checked_add(q)?.checked_add(r.checked_add(s)?)? / 4);
            Pair { wide: middle(a0.wide, a1.wide, b0.wide, b1.wide)?, tall: middle(a0.tall, a1.tall, b0.tall, b1.tall)? }
        };
        let knot = self.knot_mut(2, point)?;
        knot.now = meet;
        knot.touched = Pair { wide: true, tall: true };
        if self.subpixel_across() {
            self.between(point, b_end, b_start)?;
        }
        Some(())
    }

    /// 基準の点の動きだけ点を動かす命令。
    #[flux_rs::spec(fn(&mut Self, Carry) -> Option<()>)]
    fn carry(&mut self, op: Carry) -> Option<()> {
        match op {
            Carry::Points { first } => {
                let (_, base, by) = self.reference_shift(first)?;
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    self.shift(2, point, by)?;
                    if self.subpixel_across() {
                        self.link(base, point, false)?;
                    }
                }
            }
            Carry::Contour { first } => {
                let contour = self.index()?;
                let (zone, base, by) = self.reference_shift(first)?;
                let same = *self.state.zones.get(2)? == zone;
                let (from, end) = match *self.state.zones.get(2)? {
                    Zone::Twilight => ((contour == 0).then_some(0)?, self.twilight.len()),
                    Zone::Glyph => (
                        match contour.checked_sub(1) {
                            Some(before) => *self.ends.get(before)?,
                            None => 0,
                        },
                        *self.ends.get(contour)?,
                    ),
                };
                for point in (from..end).filter(|point| !same || *point != base) {
                    self.shift(2, point, by)?;
                }
            }
            Carry::Zone { first } => {
                let target = self.zone()?;
                let (zone, base, by) = self.reference_shift(first)?;
                let end = match target {
                    Zone::Twilight => self.twilight.len(),
                    Zone::Glyph => self.ends.last().copied().absent(Absent::NotFound, 0),
                };
                for (at, knot) in self.points_mut(target).get_mut(..end)?.iter_mut().enumerate() {
                    if target != zone || at != base {
                        knot.now.wide = knot.now.wide.checked_add(by.wide)?;
                        knot.now.tall = knot.now.tall.checked_add(by.tall)?;
                    }
                }
            }
            Carry::Pixels => {
                let distance = self.pop()?;
                let free = self.state.freedom;
                let by = Pair { wide: muldiv(distance, free.x, UNIT)?, tall: muldiv(distance, free.y, UNIT)? };
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    if !self.widens(point, by.wide)? && self.pushes(point)? {
                        self.shift(2, point, by)?;
                    }
                }
            }
        }
        Some(())
    }

    /// 点を測り、直し、補う命令。
    #[flux_rs::spec(fn(&mut Self, Adjust) -> Option<()>)]
    fn adjust(&mut self, op: Adjust) -> Option<()> {
        match op {
            Adjust::Untouch => {
                let point = self.index()?;
                let free = self.state.freedom;
                let knot = self.knot_mut(0, point)?;
                knot.touched.wide &= free.x == 0;
                knot.touched.tall &= free.y == 0;
            }
            Adjust::Untouched(axis) => {
                if matches!(axis, Axis::X) {
                    self.adjust_across()?;
                }
                if let Some(glyph) = self.glyph.as_mut() {
                    match axis {
                        Axis::X => glyph.filled_across = true,
                        Axis::Y => glyph.filled_up = true,
                    }
                }
                self.fill(axis)?;
            }
            Adjust::Interpolate => self.interpolate()?,
            Adjust::Coordinate { original } => {
                let point = self.index()?;
                let knot = self.knot(2, point)?;
                let value = if original {
                    self.project(self.state.dual, knot.first.wide, knot.first.tall)?
                } else {
                    self.project(self.state.projection, knot.now.wide, knot.now.tall)?
                };
                self.stack.push(value);
            }
            Adjust::Measure { original } => {
                let (top, below) = (self.index()?, self.index()?);
                let (to, from) = (self.knot(0, below)?, self.knot(1, top)?);
                let distance = if original { self.original_apart(to, from, self.shadowed(0, 1)?)? } else { self.now_apart(to, from)? };
                self.stack.push(distance);
            }
            Adjust::DeltaPoint { step } => self.delta(step, Delta::Point)?,
            Adjust::FlipPoints => {
                for _ in 0..self.repeats() {
                    let point = self.index()?;
                    let knot = self.knots.get_mut(point)?;
                    knot.on = !knot.on;
                }
            }
            Adjust::FlipRange { on } => {
                let (last, first) = (self.index()?, self.index()?);
                for knot in self.knots.get_mut(first..last.checked_add(1)?)? {
                    knot.on = on;
                }
            }
        }
        Some(())
    }

    /// IP: 下ろした点を、基準の点 1 と 2 の元の間隔の比を保つ所へ動かす。
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    fn interpolate(&mut self) -> Option<()> {
        let (one, two) = (self.reference(1)?, self.reference(2)?);
        let twilight = self.shadowed(0, 1)? || *self.state.zones.get(2)? == Zone::Twilight;
        let (low, high) = (self.knot(0, one)?, self.knot(1, two)?);
        // 元の間隔は、字の区域では大きさを掛ける前の em の単位で測る (比だけを使う)。
        let original = |machine: &Self, to: Knot| {
            let (end, start) = if twilight { (to.first, low.first) } else { (to.units, low.units) };
            machine.apart(machine.state.dual, end, start)
        };
        let whole = original(self, high)?;
        let span = self.now_apart(high, low)?;
        for _ in 0..self.repeats() {
            let point = self.index()?;
            let knot = self.knot(2, point)?;
            let part = original(self, knot)?;
            let target = match whole {
                0 => self.original_apart(knot, low, twilight)?,
                _ => muldiv(part, span, whole)?,
            };
            let now = self.now_apart(knot, low)?;
            self.travel(2, point, target.checked_sub(now)?)?;
            if self.subpixel_across() {
                self.between(point, one, two)?;
            }
        }
        Some(())
    }

    /// IUP: 輪郭ごとに、触っていない点を、輪郭の上で前後の触った点の間に補間する。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 触った点の無い輪郭はそのまま。触っていない点は、元の座標が前後の触った点の間なら比を保つ所へ、外なら近い方と同じだけ動かした @test(the_untouched_points_keep_their_proportion)
    #[flux_rs::spec(fn(&mut Self, Axis) -> Option<()>)]
    fn fill(&mut self, axis: Axis) -> Option<()> {
        let mut from = 0;
        for end in self.ends.clone() {
            let contour = self.knots.get_mut(from..end)?;
            from = end;
            let mut touched = Vec::new();
            for (at, knot) in contour.iter().enumerate() {
                if knot.touched.along(axis) {
                    touched.push(at);
                }
            }
            for (order, &before) in touched.iter().enumerate() {
                let after = *touched.get(order.checked_add(1)?).or(touched.first())?;
                let ends = (*contour.get(before)?, *contour.get(after)?);
                let mut at = before;
                loop {
                    at = at.checked_add(1).filter(|next| *next < contour.len()).absent(Absent::PastEnd, 0);
                    if at == after {
                        break;
                    }
                    let knot = contour.get_mut(at)?;
                    *knot.now.along_mut(axis) = between(knot, &ends.0, &ends.1, axis)?;
                }
            }
        }
        Some(())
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
