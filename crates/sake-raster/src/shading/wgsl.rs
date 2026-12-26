//! 読んだシェーダー ([`Recipe`]) を、CPU の実行 (`run.rs`) と同じ手順の WGSL に書き直す。
//!
//! 一つの呼び出しが 2×2 の画素の組 (四つの並び) を進める。レジスタの要素は `vec4<u32>` で、要素の一つが一つの並びである。
//! 分岐と繰り返しは `run.rs` と同じ、続いている並びの覆いで表す。そのため標本の段の座標の差は、GPU の微分に頼らず、
//! 組の中の並びの差で求まる。
//!
//! 生成する部分は、呼ぶ側が次を足して一つのモジュールにする。
//! - `fn sample(view: u32, sampler: u32, at: Reg, given: bool, level: vec4<u32>) -> Reg`
//! - `inputs` に値を置いて `shade()` を呼び、`outputs`・`depth`・`kept` を読む入口。

use core::fmt::Write as _;

use sake_num::{Absent, OrAbsent as _};

use super::program::{Binary, Moved, PARTS, Place, Read, Recipe, Lod, Sample, Stage, Step, Unary, Value, Write};
use super::run::{MOST_ROUNDS, inner, word, operands};

pub mod bindings;
pub mod draw;
pub mod merging;

/// 標本の関数 `sample` と、それが読むバッファの宣言。`translate` の後ろに足す。
pub const TEXTURE: &str = include_str!("wgsl/texture.wgsl");

/// 深さとステンシルの試しと混ぜの WGSL。[`translate`] の答えの後に続ける。
pub const OUTPUT: &str = include_str!("wgsl/output.wgsl");

/// どのシェーダーにも共通の宣言と補助の関数。
const COMMON: &str = include_str!("wgsl/common.wgsl");

/// 段の定数のバッファを置く組の番号。
///
/// # 契約
/// - 後: 頂点は 0、画素は 1 @test(every_step_becomes_valid_wgsl)
#[must_use]
pub(super) const fn group(stage: Stage) -> u32 {
    match stage {
        Stage::Vertex => 0,
        Stage::Pixel => 1,
    }
}

/// シェーダー `code` の宣言と `shade()`。
///
/// # 契約
/// - 後: 呼ぶ側の `sample` と入口を足すと、検査に通るモジュールになる @test(every_step_becomes_valid_wgsl)
///
/// 篩型で絞らない: どの命令の並びでも (外の番号は 0 を読み、書かない)
#[must_use]
pub fn translate(code: &Recipe) -> String {
    let mut made = Writer { code, text: String::from(COMMON), open: Vec::new(), next: 0 };
    made.declarations();
    made.body();
    made.text
}

/// 開いた条件か繰り返し。番号は、戻す並びの変数の名前に使う。
#[derive(Clone, Copy, Debug)]
enum Open {
    /// 条件。
    If(usize),
    /// 繰り返し。
    Loop(usize),
}

/// 番号で引くレジスタの並び。
#[derive(Clone, Copy, Debug)]
enum File {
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
struct Writer<'a> {
    /// シェーダー。
    code: &'a Recipe,
    /// 書いた文。
    text: String,
    /// 開いた条件と繰り返し。
    open: Vec<Open>,
    /// 次の変数の番号。
    next: usize,
}

impl Writer<'_> {
    /// 一行を足す。
    ///
    /// # 契約
    /// - 後: `line` と改行を足した @test(every_step_becomes_valid_wgsl)
    /// - 変える: self.text
    fn line(&mut self, line: core::fmt::Arguments<'_>) {
        // String への書き込みは失敗しない。
        self.text.write_fmt(line).ok();
        self.text.push('\n');
    }

    /// 番号の並びの名前と長さ。
    ///
    /// # 契約
    /// - 後: 無い並びは長さ 0 @test(every_step_becomes_valid_wgsl)
    fn file(&self, file: File) -> (String, usize) {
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
    fn slots(&self) -> Vec<u32> {
        let mut slots: Vec<u32> = self.code.buffers.iter().map(|(slot, _)| *slot).collect();
        slots.sort_unstable();
        slots.dedup();
        slots
    }

    /// レジスタと定数の宣言と、番号のずれを引く補助の関数。
    ///
    /// # 契約
    /// - 後: 長さが 0 の並びは宣言しない @test(every_step_becomes_valid_wgsl)
    /// - 変える: self.text
    fn declarations(&mut self) {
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
    /// - 変える: self
    fn body(&mut self) {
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
    /// - 変える: self.text
    fn close(&mut self, open: Open) {
        match open {
            Open::If(id) => {
                self.line(format_args!("live = before{id};"));
                self.line(format_args!("}}"));
            }
            Open::Loop(id) => {
                self.line(format_args!("continuing {{ rounds{id} += 1u; break if !any(live != vec4<u32>()) || rounds{id} >= {MOST_ROUNDS}u; }}"));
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
    /// - 変える: self.next
    const fn fresh(&mut self) -> usize {
        let id = self.next;
        self.next = self.next.saturating_add(1);
        id
    }

    /// 命令一つ。
    ///
    /// # 契約
    /// - 後: `run.rs` の同じ命令と同じ順に読み書きする文 @test(every_step_becomes_valid_wgsl)
    /// - 変える: self
    fn step(&mut self, step: &Step) {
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
            Step::Choose(to, test, a, b) => self.parts(to, |made, part| format!("choose(truth({} != vec4<u32>()), {}, {})", made.read(test, part), made.read(a, part), made.read(b, part))),
            Step::Dot(width, to, a, b) => {
                let sum = inner(*width, |part| (self.read(a, part), self.read(b, part)), |op, a: &String, b: &String| binary(op, a, b));
                self.line(format_args!("{{ let sum = {sum};"));
                self.write(to, &[const { String::new() }; PARTS].map(|_| String::from("sum")));
                self.line(format_args!("}}"));
            }
            Step::Sample(sample) => self.sample(sample),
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
                self.line(format_args!("loop {{"));
                self.open.push(Open::Loop(id));
            }
            Step::Leave(wanted, test) => {
                let id = self.fresh();
                let passed = self.passes(*wanted, test);
                self.line(format_args!("{{ let left{id} = live & {passed};"));
                self.line(format_args!("live = live & ~left{id};"));
                // 繰り返しの中の条件の後でも、出た並びは続かない。
                let inner: Vec<usize> = self.open.iter().rev().map_while(|open| if let Open::If(frame) = open { Some(*frame) } else { None }).collect();
                for frame in inner {
                    self.line(format_args!("before{frame} = before{frame} & ~left{id};"));
                    self.line(format_args!("rest{frame} = rest{frame} & ~left{id};"));
                }
                self.line(format_args!("}}"));
            }
            Step::EndLoop(_) => {
                if let Some(open @ Open::Loop(_)) = self.open.last().copied() {
                    self.open.pop();
                    self.close(open);
                }
            }
            Step::Return => self.line(format_args!("return;")),
        }
    }

    /// 置き場所 `place` の、番号に `shift` を足した所の要素 `part` を読む式。
    ///
    /// # 契約
    /// - 後: 並びの外は 0 @test(every_step_becomes_valid_wgsl)
    fn stored(&self, place: Place, shift: Option<&str>, part: usize) -> String {
        let none = || String::from("vec4<u32>()");
        let register = |file: File, at: usize| {
            let (name, len) = self.file(file);
            if len == 0 {
                return none();
            }
            let Some(shift) = shift else {
                return if at < len { format!("{name}[{at}][{part}]") } else { none() };
            };
            format!("load_{name}({}u, {shift}, {part}u)", word(at))
        };
        match place {
            Place::Temp(at) => register(File::Temp, at),
            Place::Input(at) => register(File::Input, at),
            Place::Output(at) => register(File::Output, at),
            Place::Array(array, at) => register(File::Array(array), at),
            Place::Constant(slot, at) => match u32::try_from(slot).ok().filter(|slot| self.slots().contains(slot)) {
                Some(slot) => format!("load_cb{slot}({}u, {}, {part}u)", word(at), shift.absent(Absent::Omitted, "vec4<u32>()")),
                None => none(),
            },
            Place::Table(_) if self.code.table.is_empty() => none(),
            Place::Table(at) => format!("load_table({}u, {}, {part}u)", word(at), shift.absent(Absent::Omitted, "vec4<u32>()")),
            Place::Depth => String::from("depth"),
        }
    }

    /// 番号に足す値の式。
    ///
    /// # 契約
    /// - 後: レジスタの要素の値 @test(every_step_becomes_valid_wgsl)
    fn shift(&self, moved: Moved) -> String {
        self.stored(Place::Temp(moved.temp), None, moved.part)
    }

    /// 読む引数 `read` の要素 `part` の式。
    ///
    /// # 契約
    /// - 後: 並べ替え・番号のずれ・絶対値・符号の順に求める式 @test(every_step_becomes_valid_wgsl)
    fn read(&self, read: &Read, part: usize) -> String {
        let value = match &read.value {
            // 即値は関数を通す。定数の式にすると、GPU の側は折り返しや 32 以上のずれを拒む。
            Value::Literal(parts) => format!("given_word({}u)", parts.get(part).copied().absent(Absent::PastEnd, 0)),
            Value::Register { place, moved, parts } => {
                let shift = moved.map(|moved| self.shift(moved));
                self.stored(*place, shift.as_deref(), parts.get(part).copied().absent(Absent::PastEnd, 0))
            }
        };
        match (read.absolute, read.negative) {
            (false, false) => value,
            (false, true) => format!("negated({value})"),
            (true, false) => format!("magnitude({value})"),
            (true, true) => format!("negative_magnitude({value})"),
        }
    }

    /// 引数二つの命令。
    ///
    /// # 契約
    /// - 後: `run.rs` の同じ命令と同じ引数の読み方の文 @test(every_step_becomes_valid_wgsl)
    /// - 変える: self
    fn two(&mut self, op: Binary, to: &Write, reads: [&Read; 2]) {
        self.parts(to, |made, part| {
            let [a, b] = operands(op, reads, |read| made.read(read, part), |read| made.integer(read, part));
            binary(op, &a, &b)
        });
    }

    /// 整数として読む引数 `read` の要素 `part` の式。
    ///
    /// # 契約
    /// - 後: `run.rs` の `integer` と同じ値の式 @test(every_step_becomes_valid_wgsl)
    fn integer(&self, read: &Read, part: usize) -> String {
        let value = self.read(&Read { negative: false, ..*read }, part);
        if read.negative { unary(Unary::Negate, &value) } else { value }
    }

    /// 二つの書く先の命令。両方の値を求めてから書く。
    ///
    /// # 契約
    /// - 後: `run.rs` の `both` と同じ順の文 @test(every_step_becomes_valid_wgsl)
    /// - 変える: self
    fn both<F: Fn(&Self, usize) -> [String; 2]>(&mut self, to: [&Write; 2], act: F) {
        self.line(format_args!("{{"));
        for part in 0..PARTS {
            let [first, second] = act(self, part);
            self.line(format_args!("let pair0_{part} = {first};"));
            self.line(format_args!("let pair1_{part} = {second};"));
        }
        for (at, to) in to.into_iter().enumerate() {
            self.write(to, &core::array::from_fn(|part| format!("pair{at}_{part}")));
        }
        self.line(format_args!("}}"));
    }

    /// 条件 `test` の、真偽が `wanted` の並びの式。
    ///
    /// # 契約
    /// - 後: 0 でないことが `wanted` に等しい並びは全てのビットが 1 @test(every_step_becomes_valid_wgsl)
    fn passes(&self, wanted: bool, test: &Read) -> String {
        let relation = if wanted { "!=" } else { "==" };
        format!("truth({} {relation} vec4<u32>())", self.read(test, 0))
    }

    /// 書く引数 `to` へ、要素ごとの値の式 `values` を書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素の、続いている並びだけを変える文。並びの外は書かない @test(every_step_becomes_valid_wgsl)
    /// - 変える: self.text
    fn write(&mut self, to: &Write, values: &[String; PARTS]) {
        let Some(place) = to.place else { return };
        self.line(format_args!("{{"));
        if let Some(moved) = to.moved {
            let shift = self.shift(moved);
            self.line(format_args!("let shift = {shift};"));
        }
        // 全ての値を求めてから書く (書く先を読む命令も、前の値を読む)。
        for (part, (value, wanted)) in values.iter().zip(to.mask).enumerate() {
            if wanted {
                let value = if to.saturate { format!("unit({value})") } else { value.clone() };
                self.line(format_args!("let new{part} = {value};"));
            }
        }
        for (part, wanted) in to.mask.into_iter().enumerate() {
            if !wanted {
                continue;
            }
            let (file, at) = match place {
                Place::Temp(at) => (File::Temp, at),
                Place::Output(at) => (File::Output, at),
                Place::Array(array, at) => (File::Array(array), at),
                Place::Depth => {
                    self.line(format_args!("depth = choose(live, new{part}, depth);"));
                    continue;
                }
                Place::Input(_) | Place::Constant(..) | Place::Table(_) => continue,
            };
            let (name, len) = self.file(file);
            if len == 0 {
                continue;
            }
            if to.moved.is_some() {
                self.line(format_args!("store_{name}({}u, shift, {part}u, new{part}, live);", word(at)));
            } else if at < len {
                self.line(format_args!("{name}[{at}][{part}] = choose(live, new{part}, {name}[{at}][{part}]);"));
            }
        }
        self.line(format_args!("}}"));
    }

    /// 要素ごとに `act` で求めた値を `to` へ書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素だけの式を作る @test(every_step_becomes_valid_wgsl)
    /// - 変える: self
    fn parts<F: Fn(&Self, usize) -> String>(&mut self, to: &Write, act: F) {
        let mut values = [const { String::new() }; PARTS];
        for (part, (value, wanted)) in values.iter_mut().zip(to.mask).enumerate() {
            if wanted {
                *value = act(self, part);
            }
        }
        self.write(to, &values);
    }

    /// 標本の命令。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書く文 @test(every_step_becomes_valid_wgsl)
    /// - 変える: self
    fn sample(&mut self, sample: &Sample) {
        let at: [String; PARTS] = core::array::from_fn(|part| self.read(&sample.at, part));
        let (given, level) = match &sample.lod {
            Lod::Slopes => (false, String::from("vec4<u32>()")),
            Lod::Given(level) => (true, self.read(level, 0)),
        };
        self.line(format_args!("{{ let found = sample({}u, {}u, Reg({}), {given}, {level});", word(sample.view), word(sample.sampler), at.join(", ")));
        let values = sample.parts.map(|part| format!("found[{}]", part.min(PARTS.saturating_sub(1))));
        self.write(&sample.to, &values);
        self.line(format_args!("}}"));
    }
}

/// 引数一つの命令の式。
///
/// # 契約
/// - 後: `common.wgsl` の、命令に当たる関数の呼び出し @test(every_step_becomes_valid_wgsl)
fn unary(op: Unary, a: &str) -> String {
    let name = match op {
        Unary::Move => return String::from(a),
        Unary::Not => return format!("~({a})"),
        Unary::Negate => return format!("(vec4<u32>() - {a})"),
        Unary::Exp => "exponent",
        Unary::Fraction => "fraction",
        Unary::ToInt => "to_int",
        Unary::ToUint => "to_uint",
        Unary::FromInt => "from_int",
        Unary::FromUint => "from_uint",
        Unary::Log => "logarithm",
        Unary::Nearest => "nearest",
        Unary::Floor => "floored",
        Unary::Ceil => "ceiled",
        Unary::Trunc => "truncated",
        Unary::InverseRoot => "inverse_root",
        Unary::Root => "root",
    };
    format!("{name}({a})")
}

/// 引数二つの命令の式。
///
/// # 契約
/// - 後: `common.wgsl` の関数の呼び出しか、整数の演算子 @test(every_step_becomes_valid_wgsl)
fn binary(op: Binary, a: &str, b: &str) -> String {
    let name = match op {
        Binary::And => return format!("(({a}) & ({b}))"),
        Binary::Or => return format!("(({a}) | ({b}))"),
        Binary::Xor => return format!("(({a}) ^ ({b}))"),
        Binary::AddInt => return format!("(({a}) + ({b}))"),
        Binary::SubtractInt => return format!("(({a}) - ({b}))"),
        Binary::EqualInt => return format!("truth(({a}) == ({b}))"),
        Binary::UnequalInt => return format!("truth(({a}) != ({b}))"),
        Binary::LessUint => return format!("truth(({a}) < ({b}))"),
        Binary::MinUint => return format!("min({a}, {b})"),
        Binary::MaxUint => return format!("max({a}, {b})"),
        Binary::AtLeastUint => return format!("truth(({a}) >= ({b}))"),
        Binary::Left => return format!("(({a}) << (({b}) & vec4<u32>(31u)))"),
        Binary::RightUint => return format!("(({a}) >> (({b}) & vec4<u32>(31u)))"),
        Binary::Add => "added",
        Binary::Mul => "multiplied",
        Binary::Div => "divided",
        Binary::Min => "smaller",
        Binary::Max => "larger",
        Binary::Equal => "equal",
        Binary::Unequal => "unequal",
        Binary::Less => "less",
        Binary::AtLeast => "at_least",
        Binary::LessInt => "less_int",
        Binary::AtLeastInt => "at_least_int",
        Binary::MinInt => "smaller_int",
        Binary::MaxInt => "larger_int",
        Binary::Right => "shifted",
    };
    format!("{name}({a}, {b})")
}

#[cfg(test)]
mod tests;
