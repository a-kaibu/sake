//! テクスチャを読む組み込み関数。
use super::*;

impl Lower<'_> {
    /// 標本を取るメソッド。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 標本を取るメソッド @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, (usize, u32), &str, &[Expr], &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn sampled(&mut self, resource: (usize, u32), name: &'static str, all: &[Expr], expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let (op, fixed) = match name {
            "Sample" => (Op::SAMPLE, 2),
            "SampleBias" => (Op::SAMPLE_B, 3),
            "SampleLevel" => (Op::SAMPLE_L, 3),
            "SampleGrad" => (Op::SAMPLE_D, 4),
            "SampleCmp" => (Op::SAMPLE_C, 3),
            "SampleCmpLevelZero" => (Op::SAMPLE_C_LZ, 3),
            "CalculateLevelOfDetail" | "CalculateLevelOfDetailUnclamped" => (Op::LOD, 2),
            "Gather" | "GatherRed" | "GatherGreen" | "GatherBlue" | "GatherAlpha" => (Op::GATHER, 2),
            "GatherCmp" | "GatherCmpRed" | "GatherCmpGreen" | "GatherCmpBlue" | "GatherCmpAlpha" => (Op::GATHER_C, 3),
            _ => return Err(Stuck::Refused(Refusal::TextureMethod)),
        };
        let supported = match op {
            Op::LOD | Op::GATHER => self.target.major >= 5 || self.target.minor >= 1,
            Op::GATHER_C => self.target.major >= 5,
            _ => true,
        };
        if !supported || (op == Op::GATHER && self.target.major < 5 && !matches!(name, "Gather" | "GatherRed")) {
            return Ok(self.unmapped(expr));
        }
        let (given, rest) = all.split_at_checked(fixed).ok_or(Stuck::Wrong)?;
        let (sampler, values) = given.split_first().ok_or(Stuck::Wrong)?;
        let sampler = thing(&self.eval(sampler)?)?;
        if matches!(op, Op::SAMPLE | Op::SAMPLE_B | Op::SAMPLE_C | Op::LOD) {
            self.slopes.push(expr.place);
        }
        let mut sources = Vec::new();
        for own in values {
            sources.push(self.read(own)?);
        }
        let channel = match name {
            "GatherGreen" | "GatherCmpGreen" => 1,
            "GatherBlue" | "GatherCmpBlue" => 2,
            "GatherAlpha" | "GatherCmpAlpha" => 3,
            _ => 0,
        };
        let width = match op {
            Op::SAMPLE_C | Op::SAMPLE_C_LZ => 1,
            Op::LOD => 2,
            _ => 4,
        };
        let sources: Vec<&[Cell]> = sources.iter().map(Vec::as_slice).collect();
        let fetch = Fetch { resource: Some(resource), sampler: Some(sampler), channel, ..Fetch::default() };
        let offset = match rest {
            [] => [0; 3],
            [own] if sort_of(&own.kind) == Sort::Int => {
                if op.gathers() && self.target.major >= 5 {
                    let offset = self.eval(own)?;
                    return Ok(self.gather(op, &sources, &offset, fetch));
                }
                self.fixed(own, 1, expr.place)?
            }
            [_, _, _, _] if op.gathers() => return self.spread(op, &sources, rest, &fetch),
            _ => return Err(Stuck::Refused(Refusal::TextureStatus)),
        };
        let fetch = Fetch { offset, ..fetch };
        let made = self.build.fetch(op, width, &sources, fetch);
        let first = usize::from(name == "CalculateLevelOfDetailUnclamped");
        Ok(made.into_iter().skip(first).take(layout::count(&expr.kind)).collect())
    }

    /// 番号の位置を、4 個の成分にする。
    ///
    /// # 契約
    /// - 後: 番号の位置を、4 個の成分にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&[Cell]) -> Vec<Cell>)]
    pub(super) fn addressed(cells: &[Cell]) -> Vec<Cell> {
        let last = cells.last().copied().absent(Absent::Empty, Cell::new(Base::Lost));
        cells.iter().copied().chain(core::iter::repeat(last)).take(4).collect()
    }
}
