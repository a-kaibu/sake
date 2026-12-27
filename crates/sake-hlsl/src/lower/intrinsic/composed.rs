//! ほかの命令を組み合わせる組み込み関数。
use super::*;

impl Lower<'_> {
    /// いくつかの演算を組み合わせた組み込み関数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: いくつかの演算を組み合わせた組み込み関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &str, &[Cell], &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    pub(super) fn composed(&mut self, name: &str, a: &[Cell], b: &[Cell], c: &[Cell]) -> Option<Vec<Cell>> {
        let real = Sort::Real;
        Some(match name {
            "degrees" => self.build.each(Op::MUL, &[a, &[Cell::word(0x4265_2ee1)]]),
            "radians" => self.build.each(Op::MUL, &[a, &[Cell::word(0x3c8e_fa35)]]),
            "length" if a.len() == 1 => size(a),
            "length" => {
                let own = self.dot(real, a, a);
                self.build.each(Op::SQRT, &[&[own]])
            }
            "distance" if a.len() == 1 => {
                let own = self.build.each(Op::ADD, &[&minus(a), b]);
                size(&own)
            }
            "distance" => {
                let own = self.binary(Binary::Subtract, real, a, b);
                return self.composed("length", &own, b, c);
            }
            "normalize" => {
                let own = self.dot(real, a, a);
                let own = self.build.each(Op::RSQ, &[&[own]]);
                self.build.each(Op::MUL, &[&own, a])
            }
            "sign" => {
                let (up, down) = (self.build.each(Op::LT, &[&[ZERO], a]), self.build.each(Op::LT, &[a, &[ZERO]]));
                let up: Vec<Cell> = up.iter().map(|cell| cell.minus()).collect();
                self.build.each(Op::IADD, &[&down, &up])
            }
            "fwidth" => {
                let (across, down) = (self.slope(Op::DERIV_X, Op::DERIV_X_COARSE), self.slope(Op::DERIV_Y, Op::DERIV_Y_COARSE));
                let (across, down) = (self.build.each(across, &[a]), self.build.each(down, &[a]));
                self.build.each(Op::ADD, &[&size(&across), &size(&down)])
            }
            "D3DCOLORtoUBYTE4" => {
                let order: Vec<Cell> = [2, 1, 0, 3].iter().filter_map(|&at| a.get::<usize>(at)).copied().collect();
                let own = self.build.each(Op::MUL, &[&order, &[Cell::word(0x437f_0080)]]);
                self.build.each(Op::FTOI, &[&own])
            }
            "fmod" if let Some(made) = crate::lower::constant::rest(a, b) => made,
            "fmod" => {
                let own = self.build.each(Op::DIV, &[a, b]);
                let up = self.build.each(Op::GE, &[&own, &minus(&own)]);
                let part = self.build.each(Op::FRC, &[&size(&own)]);
                let part = self.build.each(Op::MOVC, &[&up, &part, &minus(&part)]);
                self.build.each(Op::MUL, &[&part, b])
            }
            "reflect" => {
                let own = if let ([a], [b]) = (a, b) {
                    self.build.joined(Op::DP2, 1, &[&[*a, *a], &[*b, *b]])
                } else {
                    let own = self.dot(real, a, b);
                    self.build.each(Op::ADD, &[&[own], &[own]])
                };
                self.build.each(Op::MAD, &[b, &minus(&own), a])
            }
            "refract" => self.refracted(a, b, c),
            "faceforward" => {
                let own = self.dot(real, b, c);
                let own = self.build.each(Op::GE, &[&[own], &[ZERO]]);
                self.build.each(Op::MOVC, &[&own, &minus(a), a])
            }
            "lerp" => {
                let own = self.build.each(Op::ADD, &[&minus(a), b]);
                self.build.each(Op::MAD, &[c, &own, a])
            }
            "smoothstep" => {
                let own = self.build.each(Op::ADD, &[&minus(a), b]);
                let over = self.build.each(Op::DIV, &[&[ONE], &own]);
                let part = self.build.each(Op::ADD, &[&minus(a), c]);
                let part = self.build.clamped(Op::MUL, &[&part, &over]);
                let rest = self.build.each(Op::MAD, &[&part, &[TWICE], &[Cell::real(3.0)]]);
                let square = self.build.each(Op::MUL, &[&part, &part]);
                self.build.each(Op::MUL, &[&rest, &square])
            }
            "dst" => {
                let pick = |all: &[Cell], at: usize| Cell::spread(all, at);
                let own = self.build.each(Op::MUL, &[&[pick(a, 1)], &[pick(b, 1)]]);
                vec![ONE, Cell::at(&own, 0), pick(a, 2), pick(b, 3)]
            }
            "lit" => self.lit(a, b, c),
            _ => return None,
        })
    }

    /// `refract`
    ///
    /// # 契約
    /// - 後: 入る向き・法線・屈折の比から曲がった向きを作る命令の答え。全反射なら 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn refracted(&mut self, a: &[Cell], b: &[Cell], c: &[Cell]) -> Vec<Cell> {
        let square = self.build.each(Op::MUL, &[c, c]);
        let along = [self.dot(Sort::Real, a, b)];
        let rest = self.build.each(Op::MAD, &[&minus(&along), &along, &[ONE]]);
        let inside = self.build.each(Op::MAD, &[&minus(&square), &rest, &[ONE]]);
        let root = self.build.each(Op::SQRT, &[&inside]);
        let there = self.build.each(Op::GE, &[&inside, &[ZERO]]);
        let part = self.build.each(Op::MAD, &[c, &along, &root]);
        let part = self.build.each(Op::MUL, &[&part, b]);
        let made = self.build.each(Op::MAD, &[c, a, &minus(&part)]);
        self.build.each(Op::AND, &[&there, &made])
    }

    /// `lit`
    ///
    /// # 契約
    /// - 後: 環境・拡散・鏡面の光の係数と 1 の四つの成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn lit(&mut self, a: &[Cell], b: &[Cell], c: &[Cell]) -> Vec<Cell> {
        let (front, shiny) = (self.build.each(Op::GE, &[a, &[ZERO]]), self.build.each(Op::GE, &[b, &[ZERO]]));
        let both = self.build.each(Op::AND, &[&shiny, &front]);
        let power = self.build.each(Op::LOG, &[b]);
        let power = self.build.each(Op::MUL, &[&power, c]);
        let power = self.build.each(Op::EXP, &[&power]);
        let bright = self.build.each(Op::AND, &[&both, &power]);
        let near = self.build.each(Op::MAX, &[a, &[ZERO]]);
        [&[ONE][..], &near, &bright, &[ONE]].concat()
    }

    /// 条件 `cells` のどれかが 0 でなければ画素を捨てる。
    ///
    /// # 契約
    /// - 後: 条件 `cells` のどれかが 0 でなければ画素を捨てる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> ())]
    pub(in crate::lower) fn clip(&mut self, cells: &[Cell]) {
        let below = self.build.each(Op::LT, &[cells, &[ZERO]]);
        let any = self.folded(Op::OR, &below);
        if any.as_word() != Some(0) {
            self.build.steps.push(Step::Discard(any, true));
        }
    }
}
