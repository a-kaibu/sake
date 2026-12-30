//! 計算・問い合わせ・大きさごとの差の命令。

use super::*;

/// DELTA 命令が動かすもの: 点 (DELTAP) か CVT の値 (DELTAC)。
#[derive(Clone, Copy)]
pub(super) enum Delta {
    Point,
    Control,
}

impl Machine<'_> {
    /// 積んだ値だけを扱う命令。
    #[flux_rs::spec(fn(&mut Self, Stack) -> Option<()>)]
    pub(super) fn calculate(&mut self, op: Stack) -> Option<()> {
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
    pub(super) fn consult(&mut self, op: Device) -> Option<()> {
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
            Device::Information => self.information()?,
        }
        Some(())
    }

    /// DELTAP と DELTAC: 組の数を下ろし、射影の向きの大きさに当たる組だけ `target` の番号の値か点を動かす。
    #[flux_rs::spec(fn(&mut Self, i64, Delta) -> Option<()>)]
    pub(super) fn delta(&mut self, step: i64, target: Delta) -> Option<()> {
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
}
