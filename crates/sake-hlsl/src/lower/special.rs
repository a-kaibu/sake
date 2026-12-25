//! 書き先を持つ組み込み関数と、値を返さない組み込み関数。

use crate::Refusal;
use crate::tree::Expr;
use crate::lower::code::{Cell, Op};
use crate::lower::convert::{Sort, sort_of};
use crate::lower::{Lower, Stuck};

impl Lower<'_> {
    /// 書き先を持つか、値を返さない組み込み関数 `name`。違えば無い。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`。違えば `Ok(None)`
    /// - 後: 書き先を持つか、値を返さない組み込み関数 `name` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &[Expr], &Expr) -> Result<Option<Vec<Cell>>, Stuck>)]
    pub(super) fn special(&mut self, name: &'static str, all: &[Expr], expr: &Expr) -> Result<Option<Vec<Cell>>, Stuck> {
        if name == "noise" {
            return Ok(Some(self.unmapped(expr)));
        }
        let dx9 = name.starts_with("tex");
        if dx9 && self.target.major >= 4 {
            let text = "DX9-style intrinsics are disabled when not in dx9 compatibility mode.".to_owned();
            return Err(self.wrong(expr.place, "X3523", text));
        }
        match (name, all) {
            ("clip", [own]) => {
                let cells = self.read(own)?;
                self.clip(&cells);
                Ok(Some(Vec::new()))
            }
            ("sincos", [own, sin, cos]) => {
                let cells = self.read(own)?;
                let [first, second] = self.build.pair(Op::SINCOS, &[&cells]);
                self.assign(sin, &first)?;
                self.assign(cos, &second)?;
                Ok(Some(Vec::new()))
            }
            ("modf", [own, whole]) => {
                let cells = self.read(own)?;
                if sort_of(&own.kind) != Sort::Real {
                    self.assign(whole, &cells)?;
                    return Ok(Some(vec![Cell::word(0); cells.len()]));
                }
                let part = self.build.each(Op::ROUND_Z, &[&cells]);
                let minus: Vec<Cell> = part.iter().map(|cell| cell.negate()).collect();
                let rest = self.build.each(Op::ADD, &[&cells, &minus]);
                self.assign(whole, &part)?;
                Ok(Some(rest))
            }
            ("frexp", [own, power]) => self.taken(own, power).map(Some),
            ("asuint", [_, _, _]) | ("asdouble", _) => Err(Stuck::Refused(Refusal::SmallOrLargeNumber)),
            _ => self.sampling(name, all, expr),
        }
    }

    /// `frexp`
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 仮数を答え、指数を二つ目の引数に書く命令の答え @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn taken(&mut self, own: &Expr, power: &Expr) -> Result<Vec<Cell>, Stuck> {
        let cells = self.read(own)?;
        let bits = self.build.bits(&cells);
        let high = self.build.each(Op::AND, &[&bits, &[Cell::word(0x7f80_0000)]]);
        let high = self.build.each(Op::IADD, &[&high, &[Cell::word(0xc100_0000)]]);
        let there = self.build.each(Op::NE, &[&cells, &[Cell::word(0)]]);
        let high = self.build.each(Op::AND, &[&high, &there]);
        let high = self.build.each(Op::ISHR, &[&high, &[Cell::word(23)]]);
        let high = self.build.each(Op::ITOF, &[&high]);
        self.assign(power, &high)?;
        let part = if self.target.major >= 5 {
            self.build.each(Op::BFI, &[&[Cell::word(23)], &[Cell::word(0)], &bits, &[Cell::word(0x3f00_0000)]])
        } else {
            let low = self.build.each(Op::AND, &[&bits, &[Cell::word(0x007f_ffff)]]);
            self.build.each(Op::IADD, &[&low, &[Cell::word(0x3f00_0000)]])
        };
        Ok(self.build.each(Op::AND, &[&there, &part]))
    }
}
