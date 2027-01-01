//! ps_2_x の標本と勾配の命令、流れの命令の読み、2.x が外から使う操作。

use super::*;
use super::compute::position;

/// 標本と勾配の命令の誤り。
fn told(id: u32, text: &str) -> Vec<Fault> {
    vec![Fault::new(id, text.to_owned())]
}

impl Pixel20 {
    /// 宣言と定義でない命令があったことにする。
    ///
    /// # 契約
    /// - 後: 後の宣言は誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) const fn begin(&mut self) {
        self.body = true;
    }

    /// 版に無い命令があったことにする。
    ///
    /// # 契約
    /// - 後: 後の読めない成分は判定しない @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) const fn reject(&mut self) {
        (self.body, self.doubtful) = (true, true);
    }

    /// 使った命令の枠 (算術と標本)。
    ///
    /// # 契約
    /// - 後: 数えた枠 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) const fn slots(&self) -> u32 {
        self.arithmetic.saturating_add(self.samples)
    }

    /// 流れの命令と setp の元の決まり。
    ///
    /// # 契約
    /// - 拒む: 読みの決まりを持たない元なら `None`
    /// - 後: 口の数の誤りと、読みの誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) fn flow_reads(&self, sources: &[Source]) -> Option<Vec<Vec<Fault>>> {
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            reads.extend(self.reads(source, Reads::Same, 15, position(sources.len(), at))?);
        }
        Some(vec![compute::ports(sources), reads])
    }

    /// texld (texldp・texldb)・texldd・dsx・dsy・texkill。
    ///
    /// # 契約
    /// - 拒む: 測っていない書き方なら `None`
    /// - 後: 破った決まりの誤り @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(in super::super) fn texture(&mut self, head: u32, operands: &[u32]) -> Option<Step> {
        match (head & 0xFFFF, operands) {
            (0x41, &[word]) => self.kill(word),
            (0x42, &[target, coordinate, sampler]) if head >> 16 & 0xFF <= 2 => self.sampling(target, coordinate, sampler, &[]),
            (0x5D, &[target, coordinate, sampler, x, y]) => self.sampling(target, coordinate, sampler, &[x, y]),
            (0x5B | 0x5C, &[target, source]) => self.gradient(target, source),
            _ => None,
        }
    }

    fn sampling(&mut self, target: u32, coordinate: u32, sampler: u32, steps: &[u32]) -> Option<Step> {
        let target = Target::from_word(target)?;
        let (coordinate, sampler) = (Source::from_word(coordinate)?, Source::from_word(sampler)?);
        if coordinate.relative || sampler.relative || sampler.negated || sampler.register.file != File::Sampler {
            return None;
        }
        let mut rules = Vec::new();
        let coordinates = matches!(coordinate.register.file, File::Temp | File::Address);
        rules.push(if coordinates { Vec::new() } else { told(0xC0, "First source parameter for texld must be temp (r#) or texture coordinate input(t#) register.") });
        rules.push(if coordinate.negated { told(0xC5, "(First source param) Source modifier not allowed for tex* instruction.") } else { Vec::new() });
        rules.push(if coordinate.straight() { Vec::new() } else { told(0xC6, "(First source param) Source swizzles not allowed on tex* instruction.") });
        rules.push(if sampler.straight() { Vec::new() } else { told(0xC6, "(Second source param) Source swizzles not allowed on tex* instruction.") });
        rules.push(if target.saturate { told(0x1FC, "_sat not permitted on tex* instructions.") } else { Vec::new() });
        let whole = "texld* must not specify a writemask (same as full mask). texld* instructions always write 4 components, including defaults if the source texture being sampled contains fewer than 4 components. ";
        rules.push(if target.mask == 15 { Vec::new() } else { told(0x305, whole) });
        let components = *self.samplers.get(usize::try_from(sampler.register.index).ok()?)?;
        if components == 0 {
            rules.push(told(0xCB, &format!("Sampler register s{} has not been declared.", sampler.register.index)));
        } else if coordinates {
            rules.push(self.reads(&coordinate, Reads::Same, components, None)?);
        }
        for &word in steps {
            let source = Source::from_word(word).filter(|source| !source.relative && source.register.file == File::Temp)?;
            rules.push(self.reads(&source, Reads::Four, 15, None)?);
        }
        self.samples = self.samples.saturating_add(1);
        rules.push(if target.register.file == File::Pixel { told(0x196, "oCn registers may only be written using the mov instruction.") } else { self.write(target, 0)? });
        Some(Step::gather(rules))
    }

    fn gradient(&mut self, target: u32, source: u32) -> Option<Step> {
        let target = Target::from_word(target)?;
        let source = Source::from_word(source).filter(|source| !source.relative && !source.negated && source.straight())?;
        if !matches!(source.register.file, File::Temp | File::Address | File::Constant) || target.saturate {
            return None;
        }
        let read = self.reads(&source, Reads::Same, target.mask, None)?;
        self.arithmetic = self.arithmetic.saturating_add(1);
        let write = if target.register.file == File::Pixel { told(0x196, "oCn registers may only be written using the mov instruction.") } else { self.write(target, 0)? };
        Some(Step::gather(vec![read, write]))
    }

    fn kill(&mut self, word: u32) -> Option<Step> {
        let target = Target::from_word(word).filter(|target| !target.saturate)?;
        let partial = target.mask != 15;
        match target.register.file {
            File::Temp | File::Address if partial => Some(Step::fault(Fault::new(0xD0, "texkill must write all components.".to_owned()))),
            File::Temp | File::Address => {
                self.samples = self.samples.saturating_add(1);
                Some(Step::Go(Vec::new()))
            }
            File::Input if !partial => Some(Step::fault(Fault::new(0xCE, "Invalid register type for destination param.".to_owned()))),
            File::Input | File::Constant | File::Raster | File::Color | File::Texcoord | File::Integer | File::Pixel | File::Depth | File::Sampler | File::Boolean | File::Misc => None,
        }
    }
}
