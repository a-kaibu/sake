//! 標本ごとの入力と、描く先の標本の組み込み関数。

use crate::Refusal;
use crate::tree::Expr;
use crate::lower::code::{Base, Cell, Fetch, Op};
use crate::lower::signature::Stage;
use crate::lower::{Lower, Stuck, layout};

impl Lower<'_> {
    /// 標本に関わる組み込み関数 `name`。違えば無い。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`。違えば `Ok(None)`
    /// - 後: 標本に関わる組み込み関数 `name` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &[Expr], &Expr) -> Result<Option<Vec<Cell>>, Stuck>)]
    pub(super) fn sampling(&mut self, name: &'static str, all: &[Expr], expr: &Expr) -> Result<Option<Vec<Cell>>, Stuck> {
        let made = match (name, all) {
            ("EvaluateAttributeSnapped" | "EvaluateAttributeAtSample" | "EvaluateAttributeCentroid", [own, ..]) => {
                if !self.modern()? {
                    let text = format!("{} does not support pull-model attribute evaluation", self.target.name());
                    return Err(self.wrong(expr.place, "X3672", text));
                }
                self.evaluated(name, own, all.get(1), expr)?
            }
            ("GetRenderTargetSampleCount" | "GetRenderTargetSamplePosition", _) if (self.target.stage, self.target.major, self.target.minor) == (Stage::Pixel, 4, 0) => {
                self.unmapped(expr)
            }
            ("ddx_fine" | "ddx_coarse" | "ddy_fine" | "ddy_coarse", _) if self.target.major < 5 => self.unmapped(expr),
            ("CheckAccessFullyMapped", _) if self.target.major < 5 => {
                let text = "CheckAccessFullyMapped requires shader model 5 or higher".to_owned();
                return Err(self.wrong(expr.place, "X3535", text));
            }
            ("GetRenderTargetSampleCount", []) => {
                self.modern()?;
                self.build.fetch(Op::SAMPLE_INFO, 1, &[], Fetch { whole: true, ..Fetch::default() })
            }
            ("GetRenderTargetSamplePosition", [own]) => {
                self.modern()?;
                let at = self.read(own)?;
                self.build.fetch(Op::SAMPLE_POS, 2, &[&at], Fetch::default())
            }
            ("msad4", [reference, source, sum]) => {
                if !self.modern()? {
                    let text = format!("{} does not support msad4", self.target.name());
                    return Err(self.wrong(expr.place, "X3535", text));
                }
                let (reference, source, sum) = (self.read(reference)?, self.read(source)?, self.read(sum)?);
                let low = source.first().copied().unwrap_or(Cell::word(0));
                let high = source.get(1).copied().unwrap_or(low);
                let words = |all: [u32; 3]| all.map(Cell::word);
                if let (Some(low), Some(high)) = (low.as_word(), high.as_word()) {
                    let bytes: Vec<Cell> = [0, 8, 16, 24].map(|by| Cell::word(low.wrapping_shr(by) | high.checked_shl(32_u32.saturating_sub(by)).unwrap_or(0))).into();
                    let reference = vec![reference.first().copied().unwrap_or(Cell::word(0)); 4];
                    return Ok(Some(self.build.each(Op::MSAD, &[&reference, &bytes, &sum])));
                }
                let right = self.build.each(Op::USHR, &[&[low], &words([8, 16, 24])]);
                let joined = self.build.each(Op::BFI, &[&words([8, 16, 24]), &words([24, 16, 8]), &[high], &right]);
                let bytes: Vec<Cell> = core::iter::once(low).chain(joined).collect();
                let reference = vec![reference.first().copied().unwrap_or(Cell::word(0)); 4];
                let sum = if sum.len() == 1 { vec![sum.first().copied().unwrap_or(Cell::word(0)); 4] } else { sum };
                self.build.each(Op::MSAD, &[&reference, &bytes, &sum])
            }
            _ => return Ok(None),
        };
        Ok(Some(made))
    }

    /// 番号 5 の対象か。画素だけを実機で確かめた。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 番号 5 の対象か。画素だけを実機で確かめた @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self) -> Result<bool, Stuck>)]
    fn modern(&self) -> Result<bool, Stuck> {
        if self.target.stage == Stage::Pixel { Ok(self.target.major >= 5) } else { Err(Stuck::Refused(Refusal::VertexSample)) }
    }

    /// 入力 `own` を、書かれた所で補間し直す。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 入力 `own` を、書かれた所で補間し直す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &str, &Expr, Option<&Expr>, &Expr) -> Result<Vec<Cell>, Stuck>)]
    fn evaluated(&mut self, name: &'static str, own: &Expr, at: Option<&Expr>, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let cells = self.read(own)?;
        let register = |cell: &Cell| if let Base::Input(register, _) = cell.base { cell.bare().then_some(register) } else { None };
        let first = cells.first().and_then(register);
        if first.is_none() || !cells.iter().all(|cell| register(cell) == first) {
            let text = "attribute evaluation can only be done on values taken directly from inputs".to_owned();
            return Err(self.wrong(expr.place, "X3674", text));
        }
        let at = at.map(|at| self.read(at)).transpose()?;
        if name == "EvaluateAttributeSnapped" {
            let far = |cell: &Cell| cell.as_word().is_some_and(|value| !(-8..8).contains(&value.cast_signed()));
            let count = at.iter().flatten().filter(|cell| far(cell)).count();
            for _ in 0..count {
                let text = format!("{} snap offset must be in the range -8 to 7", self.target.name());
                self.wrong(expr.place, "X4593", text);
            }
            if count != 0 {
                return Err(Stuck::Wrong);
            }
        }
        let op = match name {
            "EvaluateAttributeSnapped" => Op::EVAL_SNAPPED,
            "EvaluateAttributeAtSample" => Op::EVAL_SAMPLE_INDEX,
            _ => Op::EVAL_CENTROID,
        };
        let sources: Vec<&[Cell]> = core::iter::once(cells.as_slice()).chain(at.as_deref()).collect();
        Ok(self.build.fetch(op, layout::count(&expr.kind), &sources, Fetch::default()))
    }
}
