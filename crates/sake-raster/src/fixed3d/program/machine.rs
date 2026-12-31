//! 画素シェーダーの命令を順に動かす。

use super::*;

/// 一画素の計算のレジスター。
pub(super) struct Machine<'a> {
    pub(super) temps: [Rgba; TEMPS],
    pub(super) textures: [Rgba; SAMPLERS],
    pub(super) colors: [Rgba; 2],
    pub(super) constants: &'a [Rgba; CONSTANTS],
    /// 書いた奥行。
    pub(super) depth: Option<f32>,
}

impl Machine<'_> {
    /// 引数の値。無い番号は 0。
    pub(super) fn read(&self, operand: Operand) -> Rgba {
        let held = match operand.register {
            Register::Temp(index) => self.temps.get(index),
            Register::Color(index) => self.colors.get(index),
            Register::Constant(index) => self.constants.get(index),
            Register::Texture(index) => self.textures.get(index),
        };
        let value = held.copied().absent_default(Absent::PastEnd);
        let value = match operand.replicate {
            Some(part) => [value.get(part).copied().absent(Absent::PastEnd, 0.0); 4],
            None => value,
        };
        value.map(|part| operand.modifier.apply(part))
    }

    pub(super) fn evaluate(&self, operation: Operation, bump: [f32; 4]) -> Rgba {
        let zip = |a: Rgba, b: Rgba, f: fn(f32, f32) -> f32| {
            let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (a, b);
            [f(ar, br), f(ag, bg), f(ab, bb), f(aa, ba)]
        };
        match operation {
            Operation::Move(a) => self.read(a),
            Operation::Bump(a, b) => {
                let ([ar, ag, ab, aa], [du, dv, _, _]) = (self.read(a), self.read(b));
                let [m00, m01, m10, m11] = bump;
                [ar + m00 * du + m10 * dv, ag + m01 * du + m11 * dv, ab, aa]
            }
            Operation::Add(a, b) => zip(self.read(a), self.read(b), |a, b| a + b),
            Operation::Subtract(a, b) => zip(self.read(a), self.read(b), |a, b| a - b),
            Operation::Multiply(a, b) => zip(self.read(a), self.read(b), |a, b| a * b),
            Operation::MultiplyAdd(a, b, c) => zip(zip(self.read(a), self.read(b), |a, b| a * b), self.read(c), |product, c| product + c),
            Operation::Dot3(a, b) => {
                let ([ar, ag, ab, _], [br, bg, bb, _]) = (self.read(a), self.read(b));
                [ar * br + ag * bg + ab * bb; 4]
            }
            Operation::Dot4(a, b) => {
                let ([ar, ag, ab, aa], [br, bg, bb, ba]) = (self.read(a), self.read(b));
                [ar * br + ag * bg + ab * bb + aa * ba; 4]
            }
            Operation::Interpolate(a, b, c) => {
                let (share, first, second) = (self.read(a), self.read(b), self.read(c));
                zip(zip(share, first, |share, first| share * first), zip(share, second, |share, second| (1.0 - share) * second), |a, b| a + b)
            }
            Operation::Above(a, b, c) => choose(self.read(a), self.read(b), self.read(c), |test| test > 0.5),
            Operation::Positive(a, b, c) => choose(self.read(a), self.read(b), self.read(c), |test| test >= 0.0),
        }
    }

    /// 段 `stage` の、先に読んだ値 `held` を `lookup` で使う命令の答え。
    pub(super) fn dependent(&self, phase: usize, stage: usize, held: Rgba, lookup: Lookup, inputs: &impl Inputs) -> Rgba {
        let [r, g, b, a] = held;
        let at = |u: f32, v: f32| inputs.sample(phase, stage, Place::At([f64::from(u), f64::from(v)]));
        let toward = |direction: [f32; 3]| inputs.sample(phase, stage, Place::Toward(direction));
        let dot = |row: usize| {
            let [u, v, w] = inputs.coordinates(row);
            u * r + v * g + w * b
        };
        let rows3 = || [dot(stage.saturating_sub(2)), dot(stage.saturating_sub(1)), dot(stage)];
        match lookup {
            Lookup::Bump { lit } => {
                let (matrix, [scale, offset]) = inputs.bump(stage);
                let [m00, m01, m10, m11] = matrix.map(f64::from);
                let (du, dv) = (f64::from(r), f64::from(g));
                // 固定機能の凹凸の段とは、行列の読む向きが逆 (docs/measured/d3d8.md)。
                let read = inputs.sample(phase, stage, Place::Moved([m00 * du + m01 * dv, m10 * du + m11 * dv]));
                if !lit {
                    return read;
                }
                // texbeml の明るさの元は読んだ値でなく、書く段の三つ目の座標。止めずに 4 成分に掛ける (D3D8.PS.BEML)。
                let [_, _, third] = inputs.coordinates(stage);
                let light = third * scale + offset;
                read.map(|value| value * light)
            }
            Lookup::AlphaRed => at(a, r),
            Lookup::GreenBlue => at(g, b),
            Lookup::RedGreen => at(r, g),
            Lookup::DotAlong => at(dot(stage), 0.0),
            Lookup::Dot => [dot(stage); 4],
            Lookup::Rows2 => at(dot(stage.saturating_sub(1)), dot(stage)),
            Lookup::Rows3 => toward(rows3()),
            Lookup::Product => {
                let [u, v, w] = rows3();
                [u, v, w, 1.0]
            }
            Lookup::Mirrored(constant) => {
                let [ex, ey, ez, _] = self.constants.get(constant).copied().absent_default(Absent::PastEnd);
                mirrored(rows3(), [ex, ey, ez], toward)
            }
            Lookup::Viewed => mirrored(rows3(), [1.0; 3], toward),
        }
    }

    /// 命令 `step` の、倍率と飽和を掛けた答え。
    pub(super) fn made(&self, step: Step, inputs: &impl Inputs) -> Rgba {
        let bump = match step.to {
            Register::Temp(index) => inputs.bump(index).0,
            Register::Color(_) | Register::Constant(_) | Register::Texture(_) => [0.0; 4],
        };
        self.evaluate(step.operation, bump).map(|part| {
            let scaled = part * step.scale.factor();
            if step.saturate { scaled.clamp(0.0, 1.0) } else { scaled }
        })
    }

    /// ps_1_4 の座標の引数の値。割るなら横と縦を三つ目で割る。
    pub(super) fn coordinate(&self, source: TexSource, inputs: &impl Inputs) -> [f32; 3] {
        let [x, y, z, w] = match source.from {
            TexOrigin::Set(set) => inputs.raw(set),
            TexOrigin::Temp(index) => self.temps.get(index).copied().absent_default(Absent::PastEnd),
        };
        let third = if source.fourth { w } else { z };
        if source.divide { [x / third, y / third, third] } else { [x, y, third] }
    }

    /// テクスチャの命令を一つ実行する。捨てる画素は `false`。
    pub(super) fn fetch(&mut self, phase: usize, fetch: Fetch, inputs: &impl Inputs) -> bool {
        match fetch {
            Fetch::Sample { to, stage } => self.write(to, inputs.sample(phase, stage, Place::Own)),
            Fetch::Coordinate { to, stage } => {
                let [u, v, w] = inputs.coordinates(stage).map(|part| part.clamp(0.0, 1.0));
                self.write(to, [u, v, w, 1.0]);
            }
            Fetch::Load { to, stage, source } => {
                let [u, v, _] = self.coordinate(source, inputs);
                self.write(to, inputs.sample(phase, stage, Place::At([f64::from(u), f64::from(v)])));
            }
            Fetch::Copy { to, source } => {
                let [u, v, w] = self.coordinate(source, inputs);
                self.write(to, [u, v, w, 0.0]);
            }
            Fetch::Dependent { to, stage, source, lookup } => {
                let made = self.dependent(phase, stage, self.read(source), lookup, inputs);
                self.write(to, made);
            }
            Fetch::Kill { stage } => return !inputs.coordinates(stage).iter().any(|part| *part < 0.0),
            Fetch::DepthRows { stage, source } => {
                let [r, g, b, _] = self.read(source);
                let dot = |row: usize| {
                    let [u, v, w] = inputs.coordinates(row);
                    u * r + v * g + w * b
                };
                self.depth = Some(ratio(dot(stage.saturating_sub(1)), dot(stage)));
            }
            Fetch::DepthRatio(index) => {
                let [r, g, _, _] = self.temps.get(index).copied().absent_default(Absent::PastEnd);
                self.depth = Some(ratio(r, g));
            }
            Fetch::KillTemp(index) => {
                let [r, g, b, _] = self.temps.get(index).copied().absent_default(Absent::PastEnd);
                return ![r, g, b].iter().any(|part| *part < 0.0);
            }
        }
        true
    }

    /// 命令の並びを順に実行する。捨てる画素は `false`。
    pub(super) fn phase(&mut self, phase: usize, fetches: &[Fetch], steps: &[Issue], inputs: &impl Inputs) -> bool {
        for fetch in fetches {
            if !self.fetch(phase, *fetch, inputs) {
                return false;
            }
        }
        for issue in steps {
            let first = self.made(issue.first, inputs);
            let second = issue.second.map(|step| (step, self.made(step, inputs)));
            self.store(issue.first, first);
            if let Some((step, made)) = second {
                self.store(step, made);
            }
        }
        true
    }

    /// 命令 `step` の書く成分に `made` を置く。
    pub(super) fn store(&mut self, step: Step, made: Rgba) {
        let mut merged = self.read(Operand { register: step.to, replicate: None, modifier: Modifier::Plain });
        for (index, (slot, part)) in merged.iter_mut().zip(made).enumerate() {
            if step.mask >> index & 1 != 0 {
                *slot = part;
            }
        }
        self.write(step.to, merged);
    }

    pub(super) fn write(&mut self, to: Register, value: Rgba) {
        // 二つの配列の可変の参照を一つにまとめると Flux が内部エラーで止まるので、配列ごとに書く。
        match to {
            Register::Temp(index) => {
                if let Some(slot) = self.temps.get_mut(index) {
                    *slot = value;
                }
            }
            Register::Texture(index) => {
                if let Some(slot) = self.textures.get_mut(index) {
                    *slot = value;
                }
            }
            Register::Color(_) | Register::Constant(_) => {}
        }
    }
}
