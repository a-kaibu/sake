//! 計算とサンプルの命令の検査。

use super::*;

impl Pixel20 {
    /// 算術の命令。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない命令か書き方なら `None`
    /// - 後: 使った枠と書いた成分と標本の深さを覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    #[flux_rs::spec(fn(&mut Self, u32, &[u32]) -> Option<Step>)]
    pub(super) fn compute(&mut self, opcode: u32, operands: &[u32]) -> Option<Step> {
        let shape = shape(self.profile, opcode)?;
        let (target, sources) = parts(operands, shape.sources, false)?;
        self.arithmetic = self.arithmetic.saturating_add(shape.slots);
        let [same, mask] = macro_faults(MACROS, opcode, target, &sources);
        let mut ported = ports(&sources);
        let mut rules = vec![same, mask, scalars(opcode, &sources)?];
        let mut reads = Vec::new();
        for (at, source) in sources.iter().enumerate() {
            if source.relative {
                return None;
            }
            reads.extend(self.reads(source, shape.reads, target.mask, position(sources.len(), at))?);
            // ps_2_x はどの入れ替えも読める (source_swizzle)。
            if self.profile == Profile::Two {
                rules.push(swizzle(source, position(sources.len(), at))?);
            }
        }
        // ps_2_x は、読めない成分の誤りに二つの入力の誤りを続ける (two_inputs)。
        if self.profile == Profile::Extended && !reads.is_empty() && ported.iter().all(|fault| fault.id == 0xD4) {
            reads.append(&mut ported);
        }
        rules.push(ported);
        rules.push(reads);
        let depth = sources.iter().map(|source| self.depth(source)).max().absent(Absent::Empty, 0);
        rules.push(if self.profile == Profile::Extended && target.register.file == File::Depth {
            write_depth(opcode, target, &sources)?
        } else if target.register.file == File::Pixel { self.write_color(opcode, target, &sources)? } else { self.write(target, depth)? });
        Some(Step::gather(rules))
    }

    /// 標本の命令 texld。
    ///
    /// # 契約
    /// - 拒む: 規則を持たない書き方なら `None`
    /// - 後: 標本の数と書いた成分と深さを覚え、破った決まりの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows) @test(every_broken_rule_is_not_valid)
    /// - 失敗: 変えうる self — 途中まで覚える (呼び出し元は止まる)
    #[flux_rs::spec(fn(&mut Self, &[u32]) -> Option<Step>)]
    pub(super) fn sample(&mut self, operands: &[u32]) -> Option<Step> {
        let (target, sources) = parts(operands, 2, false)?;
        let &[coordinate, sampler] = sources.as_slice() else {
            return None;
        };
        let plain = |source: &Source| source.straight() && !source.relative && !source.negated;
        let sampled = sampler.register.file == File::Sampler && plain(&sampler) && plain(&coordinate) && target.mask == 15 && !target.saturate;
        if !sampled || !matches!(coordinate.register.file, File::Temp | File::Address) || target.register.file != File::Temp {
            return None;
        }
        self.samples = self.samples.saturating_add(1);
        let components = *self.samplers.get(usize::try_from(sampler.register.index).ok()?)?;
        let undeclared = if components != 0 {
            Vec::new()
        } else if self.doubtful {
            return None;
        } else {
            vec![Fault::new(0xCB, format!("Sampler register s{} has not been declared.", sampler.register.index))]
        };
        // 宣言の無い標本化の座標の成分は見ない (undeclared_ps20)。
        let read = if components == 0 { Vec::new() } else { self.reads(&coordinate, Reads::Same, components, None)? };
        let depth = self.depth(&coordinate).max(self.depth_of(target.register.index)).saturating_add(1);
        let deep = if depth > DEEPEST {
            let text = "Shader uses texture addressing operations in a dependency chain that is too complex for the target shader model (ps_2_0) to handle.  ";
            vec![Fault::limit(Place::Instruction, 0x1AA, text.to_owned())]
        } else {
            Vec::new()
        };
        let write = self.write(target, depth)?;
        Some(Step::gather(vec![undeclared, read, deep, write]))
    }

    /// 一時レジスタ `index` の標本の深さ。
    ///
    /// # 契約
    /// - 後: 覚えた深さ。無い番号は 0 @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn depth_of(&self, index: u32) -> u32 {
        usize::try_from(index).ok().and_then(|at| self.temps.get(at)).map(|temp| temp.depth).absent(Absent::PastEnd, 0)
    }

    /// 元 `source` の値の標本の深さ (読む成分によらず、レジスタごと)。
    ///
    /// # 契約
    /// - 後: 一時レジスタなら覚えた深さ、他は 0 @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(super) fn depth(&self, source: &Source) -> u32 {
        if source.register.file == File::Temp { self.depth_of(source.register.index) } else { 0 }
    }
}

/// 一つの命令が読む定数と入力の数の決まり。
///
/// # 契約
/// - 後: 二つ以上の違う入力か、二つ以上の違う定数か、三つ以上の定数の元があればその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
pub(super) fn ports(sources: &[Source]) -> Vec<Fault> {
    let inputs = distinct(sources, |file| matches!(file, File::Address | File::Input));
    let constants = distinct(sources, |file| file == File::Constant);
    let reads = sources.iter().filter(|source| source.register.file == File::Constant).count();
    let mut faults = Vec::new();
    if inputs > 1 {
        faults.push(Fault::new(0xD4, format!("{inputs} different input (v#) or texture (t#) registers read by instruction.  Max. different input/texture registers readable per instruction is 1.")));
    }
    if constants > 1 {
        faults.push(Fault::new(0xD5, format!("{constants} different constant registers (c#) read by instruction.  Max. different constant registers readable per instruction is 1.(There is one exception: this rule does not apply to the SINCOS macro instruction.)")));
    }
    if reads > 2 {
        faults.push(Fault::new(0x40E, format!("{reads} constant registers (c#) read by instruction.  Max. constant registers readable per instruction (even if they are the same) is 2.  This is in addition to the read port limit of 1 for constants, which restricts how many *different* constants can be read. (There is one exception: none of this applies to the SINCOS macro instruction.)")));
    }
    faults
}

/// 一つの成分を読む命令の元の決まり。
///
/// # 契約
/// - 拒む: 報告の書き方を測っていなければ `None`
/// - 後: 一つの成分を並べたのでない元ごとの誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
fn scalars(opcode: u32, sources: &[Source]) -> Option<Vec<Fault>> {
    if opcode == 0x5A {
        // dp2add の三つ目の元も一つの成分を並べたもの。破ったときの報告は測っていない。
        return sources.get(2).is_some_and(Source::replicated).then(Vec::new);
    }
    let Some(name) = Edition::scalar_name(opcode) else {
        return Some(Vec::new());
    };
    let mut faults = Vec::new();
    for (at, source) in sources.iter().enumerate() {
        if !source.replicated() {
            faults.push(Fault::new(0x1A6, format!("{} {name} requires replicate swizzle for this parameter in order to select component. i.e. .x | .y | .z | .w (or rgba equivalent)", position(sources.len(), at)?)));
        }
    }
    Some(faults)
}

/// 入れ替えの決まり。
///
/// # 契約
/// - 拒む: 報告の書き方を測っていなければ `None`
/// - 後: ps_2_0 の持つ八つの入れ替えの外ならその誤り @test(sake::guests d3d9rule::the_default_host_matches_windows)
fn swizzle(source: &Source, position: Option<&'static str>) -> Option<Vec<Fault>> {
    // .xyzw・一つの成分・.yzxw・.zxyw・.wzyx。
    if source.straight() || source.replicated() || matches!(source.swizzle, 0xC9 | 0xD2 | 0x1B) {
        return Some(Vec::new());
    }
    Some(vec![Fault::new(0xCA, format!("{} Invalid source selector: {}. The only available source swizzles in this shader version are: .rgba/xyzw (same as not specifying swizzle), .r/x, .g/y, .b/z, .a/w, .gbra/yzxw, .brga/zxyw and .abgr/wzyx. ", position?, source.swizzle_text()))])
}

/// `count` 個の元のうち `at` 番目を指す、誤りの文の初め。
///
/// # 契約
/// - 拒む: 測っていない位置なら `None`
/// - 後: 元が一つなら "(Source param)"、二つ以上なら一つ目と二つ目の書き方 @test(sake::guests d3d9rule::the_default_host_matches_windows)
pub(super) const fn position(count: usize, at: usize) -> Option<&'static str> {
    match (count, at) {
        (1, 0) => Some("(Source param)"),
        (_, 0) => Some("(First source param)"),
        (_, 1) => Some("(Second source param)"),
        _ => None,
    }
}
