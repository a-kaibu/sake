//! 描き方の状態を変える命令。

use super::*;

impl Machine<'_> {
    /// 向きを決める命令。
    #[flux_rs::spec(fn(&mut Self, Direct) -> Option<()>)]
    pub(super) fn direct(&mut self, op: Direct) -> Option<()> {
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
    pub(super) fn set_state(&mut self, op: Setting) -> Option<()> {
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
}
