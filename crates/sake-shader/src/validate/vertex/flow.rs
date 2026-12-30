//! 分岐と計算の命令の検査。

use super::*;

impl Vertex {
    /// 繰り返しの始まり (rep)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中ならやめ、番号が範囲の外なら二つの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn open(&mut self, operands: &[u32]) -> Step {
        let &[word] = operands else {
            return Step::Unmeasured;
        };
        let Some(source) = Source::from_word(word).filter(|source| source.register.file == File::Integer && source.straight() && !source.relative && !source.negated) else {
            return Step::Unmeasured;
        };
        if self.looping {
            let text = "Compiled code results in loop nesting depth that exceeds limit of 1 for target (vs_2_0). ".to_owned();
            return Step::Stop(Fault::limit(Place::Instruction, 0x35E, text));
        }
        self.looping = true;
        // rep と endrep で五つの枠を使う (cost_rep_vs20)。endrep の無いシェーダーはどのみち誤り。
        self.slots = self.slots.saturating_add(5);
        let index = source.register.index;
        if index <= 15 {
            return Step::fits(true);
        }
        Step::Go(out_of_range(index, 15))
    }

    /// 繰り返しの終わり (endrep)。
    ///
    /// # 契約
    /// - 後: 繰り返しの中でなければやめる @test(sake::guests d3d9rule::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Step)]
    pub(super) fn close(&mut self, operands: &[u32]) -> Step {
        if !operands.is_empty() {
            return Step::Unmeasured;
        }
        if !self.looping {
            return Step::Stop(Fault::new(0x346, "'endrep' instruction does not match up to a 'rep'. Aborting shader validation. ".to_owned()));
        }
        self.looping = false;
        Step::fits(true)
    }

    /// 算術の命令。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 使った枠と書いた成分を覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(sake::guests d3d9perf::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Step>)]
    pub(super) fn arithmetic(&mut self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let shape = self.edition.shape(opcode)?;
        let (target, sources) = parts(operands, shape.sources, self.edition == Edition::Two)?;
        self.slots = self.slots.saturating_add(shape.slots);
        self.beyond |= sources.iter().any(|source| source.register.file == File::Constant && !source.relative && source.register.index > 255);
        if target.saturate {
            let text = "Reserved bit(s) set in destination parameter token!  Aborting validation.".to_owned();
            let stop = Step::Stop(Fault { place: Place::Word, limit: false, id: 0x133, text });
            return (self.edition == Edition::Two).then_some(stop);
        }
        let [same, mask] = macro_faults(MACROS, opcode, target, &sources);
        let mut rules = vec![same, mask, self.ports(&sources)?, self.scalars(opcode, &sources)?];
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            reads.extend(self.reads(source, at, shape.reads, target.mask)?);
        }
        rules.push(reads);
        rules.push(self.write(opcode, target, &sources)?);
        Some(Step::gather(rules))
    }

    /// 一つの命令が読む定数と入力の数の決まり。
    ///
    /// # 契約
    /// - 拒む: vs_1_1 で二つ以上の違うものを読むか、相対の番地と別の定数を一緒に読めば `None`
    /// - 後: 二つ以上の違う定数か入力を読めばその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn ports(&self, sources: &[Source]) -> Option<Vec<Fault>> {
        let (constants, inputs) = (distinct(sources, |file| file == File::Constant), distinct(sources, |file| file == File::Input));
        let relative = sources.iter().filter(|source| source.relative).count();
        let direct = sources.iter().filter(|source| source.register.file == File::Constant && !source.relative).count();
        if relative > 0 && (direct > 0 || constants > 1) {
            return None;
        }
        match (constants > 1, inputs > 1, self.edition) {
            (false, false, _) => Some(Vec::new()),
            (true, false, Edition::Two) => Some(vec![Fault::new(0x189, format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1. (There is one exception: this rule does not apply to the SINCOS instruction.)"))]),
            (false, true, Edition::Two) => Some(vec![Fault::new(0x188, format!("{inputs} different input registers (v#) read by instruction.  Max. different input registers readable per instruction is 1. "))]),
            (true, true, _) | (_, _, Edition::One) => None,
        }
    }

    /// 一つの成分を読む命令の元の決まり。
    ///
    /// # 契約
    /// - 拒む: vs_1_1 で破れば `None`、二つの元が破っても (測っていないので) `None`
    /// - 後: 一つの成分を並べたのでない元があればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn scalars(&self, opcode: u32, sources: &[Source]) -> Option<Vec<Fault>> {
        let mixed = sources.iter().filter(|source| !source.replicated()).count();
        match (Edition::scalar_name(opcode), mixed, self.edition) {
            (None, _, _) | (Some(_), 0, _) => Some(Vec::new()),
            (Some(name), 1, Edition::Two) => Some(vec![Fault::new(0x31A, format!("{name} requires replicate swizzle for source parameter(s) in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)"))]),
            (Some(_), _, _) => None,
        }
    }
}
