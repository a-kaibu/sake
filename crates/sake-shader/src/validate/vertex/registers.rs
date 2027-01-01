//! レジスターの読み書きの検査。

use super::*;

impl Vertex {
    /// `at` 番目の元 `source` を読む決まり。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない種類か番号か、vs_1_1 で書いていない a0 の相対の番地なら `None`
    /// - 後: vs_2_0 で番号が範囲の外の一時レジスタか入力なら二つの誤り。宣言していない入力の成分か、vs_1_1 で書いていない一時レジスタの成分を読めばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(super) fn reads(&self, source: &Source, at: usize, reads: Reads, mask: u32) -> Option<Vec<Fault>> {
        let index = source.register.index;
        // vs_2_0 は、相対の番地の a0 を書いたかを見ない (relative_vs20)。
        if source.relative && (source.register.file != File::Constant || (self.edition == Edition::One && !self.address)) {
            return None;
        }
        let most = if source.register.file == File::Input { 15 } else { self.edition.last_temp() };
        if matches!(source.register.file, File::Input | File::Temp) && index > most {
            return (self.edition != Edition::One && at == 0).then(|| out_of_range(index, most));
        }
        let place = usize::try_from(index).ok()?;
        let (name, held) = match source.register.file {
            // vs_2_0 は範囲の外の定数と、書いていない一時レジスタを報告しない (texcoord_vs20・unwritten_vs20)。
            File::Constant if self.edition != Edition::One || index < 256 => return Some(Vec::new()),
            File::Temp if self.edition != Edition::One => return Some(Vec::new()),
            File::Temp => ("r", *self.temps.get(place)?),
            File::Input => ("v", *self.inputs.get(place)?),
            File::Constant | File::Address | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => return None,
        };
        let missing = source.components(reads.places(mask)) & !held;
        if missing == 0 {
            return Some(Vec::new());
        }
        if matches!(reads, Reads::Within(_)) || (self.doubtful && source.register.file == File::Input) {
            return None;
        }
        let (plural, list) = (plural(missing), starred(NAMES, missing));
        Some(vec![match self.edition {
            Edition::One => Fault::new(0x146, format!("Read of uninitialized component{plural}(*) in {name}{index}: {list}")),
            Edition::Two | Edition::Extended => Fault::new(0x2BE, format!("Input register {name}{index} was not declared with a dcl statement.  Attempt to read component{plural}(*): {list}")),
        }])
    }

    /// 流れの命令と setp の元の決まり。
    ///
    /// # 契約
    /// - 拒む: 読みの決まりを持たない元なら `None`
    /// - 後: 口の数の誤りと、読みの誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) fn flow_reads(&self, sources: &[Source]) -> Option<Vec<Vec<Fault>>> {
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            reads.extend(self.reads(source, at, Reads::Same, 15)?);
        }
        Some(vec![self.ports(sources)?, reads])
    }

    /// 書く先の決まり。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない書く先なら `None`
    /// - 後: 書いた成分を覚え、番号が範囲の外か、oFog・oPts の書き方が違えばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(sake::guests d3d9perf::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32, Target, &[Source]) -> Option<Vec<Fault>>)]
    pub(super) fn write(&mut self, opcode: u32, target: Target, sources: &[Source]) -> Option<Vec<Fault>> {
        let index = target.register.index;
        if (target.register.file == File::Address) != (opcode == MOVA) && !(self.edition == Edition::One && opcode == MOV && target.mask == 1) {
            return None;
        }
        let (most, reported) = match target.register.file {
            File::Temp => (self.edition.last_temp(), true),
            File::Color => (1, true),
            File::Texcoord => (7, true),
            File::Raster if matches!(index, 1 | 2) => return self.write_scalar(opcode, target.mask, sources),
            File::Address | File::Raster => (0, false),
            File::Input | File::Constant | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => return None,
        };
        if index > most {
            let text = format!("Invalid dest reg num: {index}. Max allowed for this reg type is {most}.");
            return (reported && self.edition != Edition::One).then(|| vec![Fault::new(0x176, text)]);
        }
        self.address |= target.register.file == File::Address;
        self.output |= target.register.file == File::Raster;
        if target.register.file == File::Temp && let Some(slot) = usize::try_from(index).ok().and_then(|at| self.temps.get_mut(at)) {
            *slot |= target.mask;
        }
        Some(Vec::new())
    }

    /// 一つの成分だけの出力 (oFog・oPts) へ書く決まり。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方なら `None`
    /// - 後: 全ての成分を書かなければその誤り、vs_1_1 の mov で一つの成分を並べたのでない元を書けばその誤り @test(sake::guests d3d9perf::the_default_host_matches_windows)
    fn write_scalar(&self, opcode: u32, mask: u32, sources: &[Source]) -> Option<Vec<Fault>> {
        if mask != 15 {
            let id = if self.edition == Edition::One { 0x1E1 } else { 0x1E3 };
            return Some(vec![Fault::new(id, "Scalar output registers (oFog, oPts) must have full write mask.".to_owned())]);
        }
        match (opcode, sources, self.edition) {
            (MOV, [source], _) if source.replicated() => Some(Vec::new()),
            (MOV, [_], Edition::One) => Some(vec![Fault::new(0x1AE, MIXED_SCALAR.to_owned())]),
            _ => None,
        }
    }
}

impl Edition {
    /// 一時レジスタの最後の番号。
    ///
    /// # 契約
    /// - 後: vs_2_x は 31、他は 11 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    const fn last_temp(self) -> u32 {
        match self {
            Edition::One | Edition::Two => 11,
            Edition::Extended => 31,
        }
    }
}
