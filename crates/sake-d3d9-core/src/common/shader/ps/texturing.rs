//! テクスチャを読む命令を読む。

use super::*;

impl Reader {
    pub(super) fn fetch(&mut self, minor: Minor, code: u32, operands: &[u32]) -> Result<(), Fault> {
        if !self.program.steps.is_empty() {
            return Err(Fault::Invalid);
        }
        let (fetch, written) = match (minor, code, operands) {
            (_, TEXKILL, &[to]) => {
                let (3, stage) = named(to) else { return Err(Fault::Invalid) };
                if stage >= TEXTURES {
                    return Err(Fault::Invalid);
                }
                (Fetch::Kill { stage }, None)
            }
            (_, TEX | TEXCOORD, &[to]) => {
                let (3, stage) = named(to) else { return Err(Fault::Invalid) };
                if stage >= TEXTURES {
                    return Err(Fault::Invalid);
                }
                let to = Register::Texture(stage);
                let fetch = if code == TEX { Fetch::Sample { to, stage } } else { Fetch::Coordinate { to, stage } };
                (fetch, Some((to, ALL)))
            }
            _ => return Err(Fault::Invalid),
        };
        if self.pad.is_some() {
            return Err(Fault::Unmeasured);
        }
        // ps_1_3 までの t# の命令は、番号の順に一度ずつ。
        let stage = match fetch {
            Fetch::Sample { stage, .. } | Fetch::Coordinate { stage, .. } | Fetch::Dependent { stage, .. } | Fetch::Kill { stage } | Fetch::Load { stage, .. } => stage,
            Fetch::KillTemp(_) | Fetch::Copy { .. } | Fetch::DepthRows { .. } | Fetch::DepthRatio(_) => return Err(Fault::Invalid),
        };
        self.order(stage)?;
        if let Some((to, lanes)) = written {
            self.written(to).ok_or(Fault::Invalid)?.lanes |= lanes;
        }
        self.program.fetches.push(fetch);
        Ok(())
    }

    /// ps_1_3 までの t# の命令の番号 `stage` が、前より後か。
    pub(super) fn order(&mut self, stage: usize) -> Result<(), Fault> {
        if self.last.is_some_and(|last| last >= stage) {
            return Err(Fault::Invalid);
        }
        self.last = Some(stage);
        Ok(())
    }

    /// texbem から texm3x3 までの、先に読んだ t# を使う命令。
    pub(super) fn dependent(&mut self, minor: Minor, code: u32, operands: &[u32]) -> Result<(), Fault> {
        let least = if code == TEXM3X3 { Minor::Two } else { DEPENDENTS.iter().find(|(known, _)| *known == code).ok_or(Fault::Unmeasured)?.1 };
        if minor == Minor::Four || minor < least || !self.program.steps.is_empty() {
            return Err(Fault::Invalid);
        }
        let (&to, rest) = operands.split_first().ok_or(Fault::Invalid)?;
        let (&from, rest) = rest.split_first().ok_or(Fault::Invalid)?;
        let (3, stage) = named(to) else { return Err(Fault::Invalid) };
        let ((3, read), swizzle) = (named(from), from >> 16 & 0xFF) else { return Err(Fault::Invalid) };
        if stage >= TEXTURES || read >= stage || self.textures.get(read).is_none_or(|held| held.lanes != ALL) {
            return Err(Fault::Invalid);
        }
        let modifier = match from >> 24 & 0xF {
            0 => Modifier::Plain,
            // ps_1_1 は texm3x* だけが _bx2 を受ける。
            4 if minor > Minor::One || matches!(code, 71..=77 | TEXM3X2DEPTH | TEXM3X3) => Modifier::Signed,
            4 => return Err(Fault::Invalid),
            _ => return Err(Fault::Unmeasured),
        };
        if swizzle != 0xE4 {
            return Err(Fault::Unmeasured);
        }
        let source = Operand { register: Register::Texture(read), replicate: None, modifier };
        self.order(stage)?;
        let waiting = self.pad.take();
        if PADS.contains(&code) {
            let count = match waiting {
                None => 1,
                Some((held, count, pad)) if held == source && pad == code && code == 73 && count == 1 => 2,
                Some(_) => return Err(Fault::Unmeasured),
            };
            self.pad = Some((source, count, code));
            return Ok(());
        }
        // texm3x2depth はレジスターに書かない。pad の後にだけ続き、段の t# は読めないまま。
        if code == TEXM3X2DEPTH {
            return match waiting {
                Some((held, 1, 71)) if held == source && rest.is_empty() => {
                    self.program.fetches.push(Fetch::DepthRows { stage, source });
                    Ok(())
                }
                _ => Err(Fault::Invalid),
            };
        }
        let lookup = match code {
            67 => Lookup::Bump { lit: false },
            68 => Lookup::Bump { lit: true },
            69 => Lookup::AlphaRed,
            70 => Lookup::GreenBlue,
            82 => Lookup::RedGreen,
            83 => Lookup::DotAlong,
            85 => Lookup::Dot,
            72 => Lookup::Rows2,
            74 => Lookup::Rows3,
            86 => Lookup::Product,
            76 => {
                let &[eye] = rest else { return Err(Fault::Invalid) };
                let (2, constant) = named(eye) else { return Err(Fault::Invalid) };
                Lookup::Mirrored(constant)
            }
            77 => Lookup::Viewed,
            _ => return Err(Fault::Unmeasured),
        };
        // 行の命令は、決まった数の pad の後にだけ続く。
        let rows = match lookup {
            Lookup::Rows2 => Some((1, 71)),
            Lookup::Rows3 | Lookup::Product | Lookup::Mirrored(_) | Lookup::Viewed => Some((2, 73)),
            Lookup::Bump { .. } | Lookup::AlphaRed | Lookup::GreenBlue | Lookup::RedGreen | Lookup::DotAlong | Lookup::Dot => None,
        };
        let fits = match (waiting, rows) {
            (None, None) => true,
            (Some((held, count, pad)), Some(needed)) => held == source && (count, pad) == needed,
            (Some(_), None) | (None, Some(_)) => false,
        };
        if !fits || (!matches!(lookup, Lookup::Mirrored(_)) && !rest.is_empty()) {
            return Err(Fault::Unmeasured);
        }
        let to = Register::Texture(stage);
        self.written(to).ok_or(Fault::Invalid)?.lanes = ALL;
        self.program.fetches.push(Fetch::Dependent { to, stage, source, lookup });
        Ok(())
    }
}
