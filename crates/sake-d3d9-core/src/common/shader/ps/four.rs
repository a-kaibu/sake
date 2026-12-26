//! ps_1_4 の読み取り。phase の前後の二つの段があり、段ごとにテクスチャの命令、演算の順に並ぶ。
//!
//! 受ける形は実機 (guest/d3d8ps14.golden と d3d8psvalid.golden) で測ったもの。

use sake_raster::fixed3d::{Fetch, Phase, PixelProgram, Register, SAMPLERS, TexOrigin, TexSource};

use super::{ALL, ALPHA, BEM, COISSUE, Minor, RGB, Reader, TEXCOORD, TEXKILL, TEX, named};
use crate::common::shader::{DEF, Fault};

/// 段を分ける命令の番号。
const PHASE: u32 = 0xFFFD;
/// texdepth の命令の番号と、読める r# の番号。
const TEXDEPTH: u32 = 87;
const DEPTH_TEMP: usize = 5;
/// 赤と緑。
const RG: u8 = 0x3;
/// .xyzw・.xyz・.xyw の並び。
const WHOLE: u32 = 0xE4;
const THREE: u32 = 0xA4;
const PROJECTED: u32 = 0xF4;
/// 割る値の修飾 _dz と _dw。
const DIVIDE_Z: u32 = 9;
const DIVIDE_W: u32 = 10;

/// 読んでいる段。phase が無ければ全ての命令が後の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Part {
    First,
    Last,
}

/// 段の中の状態。
struct Stage {
    part: Part,
    /// テクスチャの命令の書いた r#。
    fetched: [bool; SAMPLERS],
    /// 前の段の終わりに書けていた成分。
    earlier: [u8; SAMPLERS],
    /// 演算が始まったか。
    computing: bool,
    /// t# の第三の成分に読んだもの (false が z、true が w)。一つの t# はシェーダー全体でどちらかだけ。
    thirds: [Option<bool>; SAMPLERS],
    /// texdepth があったか。
    deep: bool,
}

impl Stage {
    const fn of(part: Part, earlier: [u8; SAMPLERS], thirds: [Option<bool>; SAMPLERS]) -> Self {
        Stage { part, fetched: [false; SAMPLERS], earlier, computing: false, thirds, deep: false }
    }
}

/// r# の番号。
fn temp(token: u32) -> Result<usize, Fault> {
    match named(token) {
        (0, number) if number < SAMPLERS => Ok(number),
        _ => Err(Fault::Invalid),
    }
}

/// texld と texcrd の座標の引数。
fn source(stage: &Stage, texld: bool, token: u32) -> Result<TexSource, Fault> {
    let (kind, number) = named(token);
    let from = match kind {
        3 if number < SAMPLERS => TexOrigin::Set(number),
        0 if number < SAMPLERS && texld && stage.part == Part::Last && stage.earlier.get(number).is_some_and(|lanes| lanes & RGB == RGB) => TexOrigin::Temp(number),
        _ => return Err(Fault::Invalid),
    };
    let fourth = match token >> 16 & 0xFF {
        WHOLE | THREE => false,
        PROJECTED if stage.part == Part::First && matches!(from, TexOrigin::Set(_)) => true,
        _ => return Err(Fault::Invalid),
    };
    let divide = match (token >> 24 & 0xF, from, fourth) {
        (0, ..) => false,
        (DIVIDE_Z, TexOrigin::Temp(_), false) if texld => true,
        (DIVIDE_W, TexOrigin::Set(_), true) => true,
        _ => return Err(Fault::Invalid),
    };
    Ok(TexSource { from, fourth, divide })
}

impl Reader {
    /// texld・texcrd・texkill。
    fn texture_four(&mut self, stage: &mut Stage, code: u32, operands: &[u32]) -> Result<(), Fault> {
        if stage.computing {
            return Err(Fault::Invalid);
        }
        match (code, operands) {
            (TEXKILL, &[to]) => {
                if stage.part == Part::First {
                    return Err(Fault::Invalid);
                }
                if to >> 16 & 0xFFF != u32::from(ALL) {
                    return Err(Fault::Unmeasured);
                }
                let kill = match named(to) {
                    (3, number) if number < SAMPLERS => Fetch::Kill { stage: number },
                    (0, number) if stage.earlier.get(number).is_some_and(|lanes| lanes & RGB == RGB) => Fetch::KillTemp(number),
                    _ => return Err(Fault::Invalid),
                };
                self.program.fetches.push(kill);
            }
            (TEX | TEXCOORD, &[to, from]) => {
                let number = temp(to)?;
                let texld = code == TEX;
                let source = source(stage, texld, from)?;
                if let TexOrigin::Set(set) = source.from {
                    let third = stage.thirds.get_mut(set).ok_or(Fault::Invalid)?;
                    if *third.get_or_insert(source.fourth) != source.fourth {
                        return Err(Fault::Invalid);
                    }
                }
                let mask = u8::try_from(to >> 16 & 0xF).or(Err(Fault::Invalid))?;
                let wanted = match (texld, source.divide) {
                    (true, _) => ALL,
                    (false, false) => RGB,
                    (false, true) => RG,
                };
                if mask != wanted || to >> 20 & 0xFF != 0 {
                    return Err(Fault::Invalid);
                }
                let fetched = stage.fetched.get_mut(number).ok_or(Fault::Invalid)?;
                if std::mem::replace(fetched, true) {
                    return Err(Fault::Invalid);
                }
                let into = Register::Temp(number);
                self.written(into).ok_or(Fault::Invalid)?.lanes |= mask;
                self.program.fetches.push(if texld { Fetch::Load { to: into, stage: number, source } } else { Fetch::Copy { to: into, source } });
            }
            _ => return Err(Fault::Invalid),
        }
        Ok(())
    }

    /// bem: r#.rg = a.rg + 段の凹凸の行列 × b.rg。引数の修飾と書く先の修飾は演算と同じ。
    fn bump_four(&mut self, stage: &mut Stage, token: u32, operands: &[u32]) -> Result<(), Fault> {
        let &[to, first, second] = operands else { return Err(Fault::Invalid) };
        temp(to)?;
        let kinds = (named(first).0, named(second).0);
        if stage.part != Part::First || to >> 16 & 0xF != u32::from(RG) || !matches!(kinds, (0 | 2, 0)) {
            return Err(Fault::Invalid);
        }
        // 引数の並びは、そのままか一成分の繰り返しだけ。
        if [first, second].iter().any(|token| !matches!(token >> 16 & 0xFF, WHOLE | 0x00 | 0x55 | 0xAA | 0xFF)) {
            return Err(Fault::Invalid);
        }
        stage.computing = true;
        self.arithmetic(Minor::Four, token, operands)
    }

    /// texdepth を受ける形は、後の段で、前の段の書いた r5 だけ。そのあと r5 は読めない。
    fn depth_four(&mut self, stage: &mut Stage, operands: &[u32]) -> Result<(), Fault> {
        let &[to] = operands else { return Err(Fault::Invalid) };
        let number = temp(to)?;
        let written = stage.part == Part::Last && stage.earlier.get(number).is_some_and(|lanes| lanes & RGB == RGB);
        if number != DEPTH_TEMP || !written || stage.computing {
            return Err(Fault::Invalid);
        }
        self.temps.get_mut(number).ok_or(Fault::Invalid)?.lanes = 0;
        stage.deep = true;
        Ok(())
    }

    fn instruction_four(&mut self, stage: &mut Stage, token: u32, operands: &[u32]) -> Result<(), Fault> {
        match token {
            DEF => self.define(operands),
            TEX | TEXCOORD | TEXKILL => self.texture_four(stage, token, operands),
            BEM => self.bump_four(stage, token, operands),
            TEXDEPTH => self.depth_four(stage, operands),
            _ if matches!(token & !COISSUE, DEF | TEXCOORD | TEXKILL | TEX | BEM) => Err(Fault::Invalid),
            _ if token & !COISSUE > 0xFFFF => Err(Fault::Unmeasured),
            _ => {
                // v# は後の段だけで読める。
                if stage.part == Part::First && operands.iter().skip(1).any(|token| named(*token).0 == 1) {
                    return Err(Fault::Invalid);
                }
                stage.computing = true;
                self.arithmetic(Minor::Four, token, operands)
            }
        }
    }

    /// 命令の列 `list` を読む。
    pub(super) fn read_four(mut self, list: &[(u32, &[u32])]) -> Result<PixelProgram, Fault> {
        let mut parts = list.split(|(token, _)| *token == PHASE);
        let first = parts.next().ok_or(Fault::Invalid)?;
        let last = parts.next();
        if parts.next().is_some() {
            return Err(Fault::Invalid);
        }
        let (first, last) = match last {
            Some(last) => (Some(first), last),
            None => (None, first),
        };
        let mut earlier = [0; SAMPLERS];
        let mut before = None;
        let mut thirds = [None; SAMPLERS];
        if let Some(first) = first {
            let mut stage = Stage::of(Part::First, earlier, thirds);
            for (token, operands) in first {
                self.instruction_four(&mut stage, *token, operands)?;
            }
            thirds = stage.thirds;
            // phase を越えると r# のアルファは失われる。
            for (lanes, held) in earlier.iter_mut().zip(&mut self.temps) {
                held.lanes &= !ALPHA;
                *lanes = held.lanes;
            }
            before = Some(Phase { fetches: std::mem::take(&mut self.program.fetches), steps: std::mem::take(&mut self.program.steps) });
            self.slots = 0;
        }
        let mut stage = Stage::of(Part::Last, earlier, thirds);
        for (token, operands) in last {
            self.instruction_four(&mut stage, *token, operands)?;
        }
        if self.temps.first().is_none_or(|first| first.lanes != ALL) {
            return Err(Fault::Invalid);
        }
        // 受ける形の texdepth でも、画素の奥行への書き方は測っていない。
        if stage.deep {
            return Err(Fault::Unmeasured);
        }
        if let Some(Phase { fetches, steps }) = before {
            self.program.later = Phase { fetches: std::mem::replace(&mut self.program.fetches, fetches), steps: std::mem::replace(&mut self.program.steps, steps) };
        }
        Ok(self.program)
    }
}
