//! WGSL の本文を書く: 宣言と命令の列。

use super::*;

/// 開いた条件か繰り返し。番号は、戻す並びの変数の名前に使う。
#[derive(Clone, Copy, Debug)]
pub(super) enum Open {
    /// 条件。
    If(usize),
    /// 繰り返し。
    Loop(usize),
}

/// 番号で引くレジスタの並び。
#[derive(Clone, Copy, Debug)]
pub(super) enum File {
    /// 一時。
    Temp,
    /// 入力。
    Input,
    /// 出力。
    Output,
    /// 番号の一時の並び。
    Array(usize),
}

/// 書いているモジュール。
#[derive(Debug)]
pub(super) struct Writer<'a> {
    /// シェーダー。
    pub(super) code: &'a Recipe,
    /// 書いた文。
    pub(super) text: String,
    /// 開いた条件と繰り返し。
    pub(super) open: Vec<Open>,
    /// 次の変数の番号。
    pub(super) next: usize,
}

impl Writer<'_> {
    /// 一行を足す。
    ///
    /// # 契約
    /// - 後: `line` と改行を足した @test(every_step_becomes_valid_wgsl)
    pub(super) fn line(&mut self, line: core::fmt::Arguments<'_>) {
        // String への書き込みは失敗しない。
        self.text.write_fmt(line).ok();
        self.text.push('\n');
    }

    /// 番号の並びの名前と長さ。
    ///
    /// # 契約
    /// - 後: 無い並びは長さ 0 @test(every_step_becomes_valid_wgsl)
    pub(super) fn file(&self, file: File) -> (String, usize) {
        match file {
            File::Temp => (String::from("temps"), self.code.temps),
            File::Input => (String::from("inputs"), self.code.inputs),
            File::Output => (String::from("outputs"), self.code.outputs),
            File::Array(at) => (format!("arr{at}"), self.code.arrays.get(at).copied().absent(Absent::PastEnd, 0)),
        }
    }

    /// 宣言した定数のバッファの口。
    ///
    /// # 契約
    /// - 後: 重なりの無い昇順 @test(every_step_becomes_valid_wgsl)
    pub(super) fn slots(&self) -> Vec<u32> {
        let mut slots: Vec<u32> = self.code.buffers.iter().map(|(slot, _)| *slot).collect();
        slots.sort_unstable();
        slots.dedup();
        slots
    }

    /// レジスタと定数の宣言と、番号のずれを引く補助の関数。
    ///
    /// # 契約
    /// - 後: 長さが 0 の並びは宣言しない @test(every_step_becomes_valid_wgsl)
    pub(super) fn declarations(&mut self) {
        let files: Vec<File> = [File::Temp, File::Input, File::Output].into_iter().chain((0..self.code.arrays.len()).map(File::Array)).collect();
        for file in files {
            let (name, len) = self.file(file);
            if len == 0 {
                continue;
            }
            self.line(format_args!("var<private> {name}: array<Reg, {len}>;"));
            self.line(format_args!("fn load_{name}(base: u32, shift: vec4<u32>, part: u32) -> vec4<u32> {{ var made = vec4<u32>(); for (var lane = 0u; lane < 4u; lane++) {{ let at = base + shift[lane]; if at < {len}u {{ made[lane] = {name}[at][part][lane]; }} }} return made; }}"));
            self.line(format_args!("fn store_{name}(base: u32, shift: vec4<u32>, part: u32, value: vec4<u32>, live: vec4<u32>) {{ for (var lane = 0u; lane < 4u; lane++) {{ let at = base + shift[lane]; if live[lane] != 0u && at < {len}u {{ {name}[at][part][lane] = value[lane]; }} }} }}"));
        }
        if !self.code.table.is_empty() {
            let len = self.code.table.len();
            let rows: Vec<String> = self.code.table.iter().map(|[x, y, z, w]| format!("vec4<u32>({x}u, {y}u, {z}u, {w}u)")).collect();
            self.line(format_args!("var<private> table: array<vec4<u32>, {len}> = array<vec4<u32>, {len}>({});", rows.join(", ")));
            self.line(format_args!("fn load_table(base: u32, shift: vec4<u32>, part: u32) -> vec4<u32> {{ var made = vec4<u32>(); for (var lane = 0u; lane < 4u; lane++) {{ let at = base + shift[lane]; if at < {len}u {{ made[lane] = table[at][part]; }} }} return made; }}"));
        }
        let group = group(self.code.stage);
        for slot in self.slots() {
            self.line(format_args!("@group({group}) @binding({slot}) var<storage, read> cb{slot}: array<vec4<u32>>;"));
            self.line(format_args!("fn load_cb{slot}(base: u32, shift: vec4<u32>, part: u32) -> vec4<u32> {{ var made = vec4<u32>(); for (var lane = 0u; lane < 4u; lane++) {{ let at = base + shift[lane]; if at < arrayLength(&cb{slot}) {{ made[lane] = cb{slot}[at][part]; }} }} return made; }}"));
        }
    }

    /// `shade()`。
    ///
    /// # 契約
    /// - 後: 命令の順の文。開いたままの条件と繰り返しは閉じる @test(every_step_becomes_valid_wgsl)
    pub(super) fn body(&mut self) {
        self.line(format_args!("fn shade() {{"));
        self.line(format_args!("var live = vec4<u32>(0xffffffffu);"));
        self.line(format_args!("kept = live;"));
        let code = self.code;
        for step in &code.steps {
            self.step(step);
            if matches!(step, Step::Return) && self.open.is_empty() {
                break;
            }
        }
        while let Some(open) = self.open.pop() {
            self.close(open);
        }
        self.line(format_args!("}}"));
    }

    /// 条件か繰り返しを閉じる。
    ///
    /// # 契約
    /// - 後: 入る前に続いていた並びに戻す @test(every_step_becomes_valid_wgsl)
    pub(super) fn close(&mut self, open: Open) {
        match open {
            Open::If(id) => {
                self.line(format_args!("live = before{id};"));
                self.line(format_args!("}}"));
            }
            Open::Loop(id) => {
                self.line(format_args!("continuing {{ live = live | rounded{id}; rounded{id} = vec4<u32>(); rounds{id} += 1u; break if !any(live != vec4<u32>()) || rounds{id} >= {MOST_ROUNDS}u; }}"));
                self.line(format_args!("}}"));
                self.line(format_args!("live = before{id};"));
                self.line(format_args!("}}"));
            }
        }
    }

    /// 次の変数の番号。
    ///
    /// # 契約
    /// - 後: 呼ぶごとに違う番号 @test(every_step_becomes_valid_wgsl)
    pub(super) const fn fresh(&mut self) -> usize {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        id
    }

    /// 命令一つ。
    ///
    /// # 契約
    /// - 後: `run.rs` の同じ命令と同じ順に読み書きする文 @test(every_step_becomes_valid_wgsl)
    pub(super) fn step(&mut self, step: &Step) {
        match step {
            Step::One(op, to, a) => self.parts(to, |made, part| unary(*op, &made.read(a, part))),
            Step::Two(op, to, a, b) => self.two(*op, to, [a, b]),
            Step::Mad(to, a, b, c) => self.parts(to, |made, part| {
                let product = binary(Binary::Mul, &made.read(a, part), &made.read(b, part));
                binary(Binary::Add, &product, &made.read(c, part))
            }),
            Step::IntMad(to, a, b, c) => self.parts(to, |made, part| format!("(({}) * ({}) + ({}))", made.integer(a, part), made.integer(b, part), made.integer(c, part))),
            Step::Product(signed, high, low, a, b) => {
                let upper = if *signed { "signed_high" } else { "unsigned_high" };
                self.both([high, low], |made, part| {
                    let (a, b) = (made.integer(a, part), made.integer(b, part));
                    [format!("{upper}({a}, {b})"), format!("(({a}) * ({b}))")]
                });
            }
            Step::Quotient(quotient, rest, a, b) => self.both([quotient, rest], |made, part| {
                let (a, b) = (made.integer(a, part), made.integer(b, part));
                [format!("quotient({a}, {b})"), format!("remainder({a}, {b})")]
            }),
            Step::SinCos(sine, cosine, from) => self.both([sine, cosine], |made, part| {
                let angle = made.read(from, part);
                [format!("sine({angle})"), format!("cosine({angle})")]
            }),
            Step::Choose(to, test, a, b) => self.parts(to, |made, part| format!("choose(truth({} != vec4<u32>()), {}, {})", made.read(test, part), made.read(a, part), made.read(b, part))),
            Step::Dot(width, to, a, b) => {
                let sum = inner(*width, |part| (self.read(a, part), self.read(b, part)), |op, a: &String, b: &String| binary(op, a, b));
                self.line(format_args!("{{ let sum = {sum};"));
                self.write(to, &[const { String::new() }; PARTS].map(|_| String::from("sum")));
                self.line(format_args!("}}"));
            }
            Step::Sample(sample) => self.sample(sample),
            // 計算の段は WGSL に書き直さない (読み手は頂点と画素の段の宣言に無い口への書き込みを受けない)。
            Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Size(_) | Step::Gather(_) | Step::Count(..) | Step::Length(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) | Step::Extract(..) => {}
            Step::Discard(wanted, test) => {
                let passed = self.passes(*wanted, test);
                self.line(format_args!("kept = kept & ~(live & {passed});"));
            }
            Step::If(wanted, test, _) => {
                let id = self.fresh();
                let passed = self.passes(*wanted, test);
                self.line(format_args!("{{ let passed{id} = {passed};"));
                self.line(format_args!("var before{id} = live;"));
                self.line(format_args!("var rest{id} = live & ~passed{id};"));
                self.line(format_args!("live = live & passed{id};"));
                self.open.push(Open::If(id));
            }
            Step::Else(_) => {
                if let Some(Open::If(id)) = self.open.last().copied() {
                    self.line(format_args!("live = rest{id};"));
                }
            }
            Step::EndIf => {
                if let Some(open @ Open::If(_)) = self.open.last().copied() {
                    self.open.pop();
                    self.close(open);
                }
            }
            Step::Loop => {
                let id = self.fresh();
                self.line(format_args!("{{ var before{id} = live;"));
                self.line(format_args!("var rounds{id} = 0u;"));
                self.line(format_args!("var rounded{id} = vec4<u32>();"));
                self.line(format_args!("loop {{"));
                self.open.push(Open::Loop(id));
            }
            Step::Leave(exit, test) => self.leave(*exit, test.as_ref()),
            Step::EndLoop(_) => {
                if let Some(open @ Open::Loop(_)) = self.open.last().copied() {
                    self.open.pop();
                    self.close(open);
                }
            }
            Step::Return => self.line(format_args!("return;")),
        }
    }

    /// 続いている画素のうち条件の合うものを、`exit` の先まで止める。
    fn leave(&mut self, exit: Exit, test: Option<&(bool, Read)>) {
        let id = self.fresh();
        let passed = match test {
            Some((wanted, test)) => self.passes(*wanted, test),
            None => String::from("live"),
        };
        self.line(format_args!("{{ let left{id} = live & {passed};"));
        self.line(format_args!("live = live & ~left{id};"));
        // 先までの間の条件と繰り返しを抜けても、出た画素は続かない。
        for open in self.open.clone().into_iter().rev() {
            match open {
                Open::If(frame) => {
                    self.line(format_args!("before{frame} = before{frame} & ~left{id};"));
                    self.line(format_args!("rest{frame} = rest{frame} & ~left{id};"));
                }
                Open::Loop(frame) => match exit {
                    Exit::Loop => break,
                    Exit::Round => {
                        self.line(format_args!("rounded{frame} = rounded{frame} | left{id};"));
                        break;
                    }
                    Exit::Shader => {
                        self.line(format_args!("before{frame} = before{frame} & ~left{id};"));
                        self.line(format_args!("rounded{frame} = rounded{frame} & ~left{id};"));
                    }
                },
            }
        }
        self.line(format_args!("}}"));
    }
}
