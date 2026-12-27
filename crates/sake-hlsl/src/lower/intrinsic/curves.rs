//! 傾きと曲線の組み込み関数。
use super::*;

impl Lower<'_> {
    /// 隣の画素との差の命令: 4 では `old`、5 では `new`。
    ///
    /// # 契約
    /// - 後: 隣の画素との差の命令: 4 では `old`、5 では `new` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, Op, Op) -> Op)]
    pub(super) const fn slope(&self, old: Op, new: Op) -> Op {
        if self.target.major < 5 { old } else { new }
    }

    /// 多項式。`at` を掛けては足す。
    ///
    /// # 契約
    /// - 後: 多項式。`at` を掛けては足す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell], bool) -> Vec<Cell>)]
    pub(super) fn polynomial(&mut self, at: &[Cell], parts: &[Cell], first: bool) -> Vec<Cell> {
        let Some((&head, rest)) = parts.split_first() else { return Vec::new() };
        let mut own = vec![head];
        for &part in rest {
            own = if first { self.build.each(Op::MAD, &[at, &own, &[part]]) } else { self.build.each(Op::MAD, &[&own, at, &[part]]) };
        }
        own
    }

    /// 三角関数と指数の組み込み関数。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 三角関数と指数の組み込み関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &str, &[Cell], &[Cell]) -> Option<Vec<Cell>>)]
    pub(super) fn curved(&mut self, name: &str, a: &[Cell], b: &[Cell]) -> Option<Vec<Cell>> {
        if let Some(known) = a.iter().map(|cell| crate::lower::constant::curve(name, cell.as_real()?).map(Cell::real)).collect() {
            return Some(known);
        }
        Some(match name {
            "sin" => {
                let [sin, _] = self.build.pair(Op::SINCOS, &[a]);
                sin
            }
            "cos" => {
                let [_, cos] = self.build.pair(Op::SINCOS, &[a]);
                cos
            }
            "tan" => {
                let [sin, cos] = self.build.pair(Op::SINCOS, &[a]);
                self.build.each(Op::DIV, &[&sin, &cos])
            }
            "acos" => self.acos(a),
            "asin" => {
                let own = self.acos(a);
                self.build.each(Op::ADD, &[&minus(&own), &[QUARTER]])
            }
            "atan" => {
                let one = vec![ONE; a.len()];
                let own = self.angle(a, &one);
                let low = self.build.each(Op::MIN, &[a, &one]);
                let turned = self.build.each(Op::LT, &[&low, &minus(&low)]);
                self.build.each(Op::MOVC, &[&turned, &minus(&own), &own])
            }
            "atan2" => {
                let own = self.angle(a, b);
                let back = self.build.each(Op::LT, &[b, &minus(b)]);
                let back = self.build.each(Op::AND, &[&back, &[TURN.negate()]]);
                let own = self.build.each(Op::ADD, &[&own, &back]);
                let low = self.build.each(Op::MIN, &[a, b]);
                let low = self.build.each(Op::LT, &[&low, &minus(&low)]);
                let high = self.build.each(Op::MAX, &[a, b]);
                let high = self.build.each(Op::GE, &[&high, &minus(&high)]);
                let both = self.build.each(Op::AND, &[&low, &high]);
                self.build.each(Op::MOVC, &[&both, &minus(&own), &own])
            }
            "exp" => {
                let own = self.build.each(Op::MUL, &[a, &[LOG2_E]]);
                self.build.each(Op::EXP, &[&own])
            }
            "log" | "log10" => {
                let own = self.build.each(Op::LOG, &[a]);
                let scale = if name == "log" { 0x3f31_7218 } else { 0x3e9a_209b };
                self.build.each(Op::MUL, &[&own, &[Cell::word(scale)]])
            }
            "pow" => self.build.power_of(a, b),
            "ldexp" => {
                let own = self.build.each(Op::EXP, &[b]);
                self.build.each(Op::MUL, &[&own, a])
            }
            "sinh" | "cosh" | "tanh" => {
                let own = self.build.each(Op::MUL, &[a, &[LOG2_E]]);
                let (up, down) = (self.build.each(Op::EXP, &[&own]), self.build.each(Op::EXP, &[&minus(&own)]));
                if name == "tanh" {
                    let whole = self.build.each(Op::ADD, &[&up, &down]);
                    let part = self.build.each(Op::ADD, &[&up, &minus(&down)]);
                    let over = self.build.each(Op::DIV, &[&[ONE], &whole]);
                    return Some(self.build.each(Op::MUL, &[&part, &over]));
                }
                let down = if name == "sinh" { minus(&down) } else { down };
                let sum = self.build.each(Op::ADD, &[&up, &down]);
                self.build.each(Op::MUL, &[&sum, &[HALF]])
            }
            _ => return None,
        })
    }

    /// acos
    ///
    /// # 契約
    /// - 後: 実機と同じ多項式で近づけた逆余弦の命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(super) fn acos(&mut self, a: &[Cell]) -> Vec<Cell> {
        let own = self.polynomial(&size(a), &ACOS, false);
        let rest = self.build.each(Op::ADD, &[&minus(&size(a)), &[ONE]]);
        let rest = self.build.each(Op::SQRT, &[&rest]);
        let made = self.build.each(Op::MUL, &[&own, &rest]);
        let turned = self.build.each(Op::MAD, &[&made, &[TWICE], &[TURN]]);
        let below = self.build.each(Op::LT, &[a, &minus(a)]);
        let turned = self.build.each(Op::AND, &[&turned, &below]);
        self.build.each(Op::MAD, &[&own, &rest, &turned])
    }

    /// 0 から π/2 までの角度。
    ///
    /// # 契約
    /// - 後: 0 から π/2 までの角度 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], &[Cell]) -> Vec<Cell>)]
    pub(super) fn angle(&mut self, a: &[Cell], b: &[Cell]) -> Vec<Cell> {
        let (own, other) = (size(a), size(b));
        let most = self.build.each(Op::MAX, &[&own, &other]);
        let over = self.build.each(Op::DIV, &[&[ONE], &most]);
        let least = self.build.each(Op::MIN, &[&own, &other]);
        let part = self.build.each(Op::MUL, &[&least, &over]);
        let square = self.build.each(Op::MUL, &[&part, &part]);
        let made = self.polynomial(&square, &ATAN, true);
        let whole = self.build.each(Op::MUL, &[&part, &made]);
        let whole = self.build.each(Op::MAD, &[&whole, &[TWICE], &[QUARTER]]);
        let steep = self.build.each(Op::LT, &[&other, &own]);
        let whole = self.build.each(Op::AND, &[&whole, &steep]);
        self.build.each(Op::MAD, &[&part, &made, &whole])
    }
}
