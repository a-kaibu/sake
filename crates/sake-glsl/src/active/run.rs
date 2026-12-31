//! 文の実行。定数の条件の枝は一方だけを進み、回数の分かる繰り返しは展開し、他は合わせる。

use crate::expression::spelled;
use crate::kind::Kind;
use super::memory::carried;
use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::tree::{Expr, Shader, Stage, Statement, Storage};
use crate::Uniform;

use super::eval::{at_or, gathered};
use super::value::{Cell, Known, Sources};

/// 実行する文の数の上限。超えれば一覧を決めない。
const STEPS: usize = 100_000;

/// 条件で抜けうる繰り返しを、値を合わせずに展開する回数。配列の要素の数の上限と同じ。
const UNROLLED: usize = 256;

/// 変数の値。
pub(super) type Env = BTreeMap<String, Vec<Cell>>;

/// 道の行き先の値。無ければ、そこへは来ない。
type Path = Option<Env>;

/// 出力に届く出どころ。
pub(super) struct Outputs {
    pub(super) sources: Sources,
}

/// 二つの道の合わさる所の値。
pub(super) fn met(one: Path, two: Path) -> Path {
    match (one, two) {
        (Some(mut one), Some(two)) => {
            for (name, cells) in two {
                match one.get_mut(&name) {
                    Some(held) => {
                        for (held, cell) in held.iter_mut().zip(&cells) {
                            *held = core::mem::take(held).joined(cell);
                        }
                    }
                    None => {
                        one.insert(name, cells);
                    }
                }
            }
            Some(one)
        }
        (one, two) => one.or(two),
    }
}

/// 繰り返しと関数から出た道。
#[derive(Default)]
pub(super) struct Exits {
    pub(super) broke: Path,
    pub(super) continued: Path,
    pub(super) returned: Path,
}

/// 実行の状態。
pub(super) struct Machine<'a> {
    pub(super) shader: &'a Shader,
    pub(super) uniforms: &'a [Uniform],
    pub(super) env: Env,
    pub(super) exits: Exits,
    /// いまの文を実行するかを決めた値の出どころ。
    pub(super) control: Sources,
    /// `discard` の有無を決めた値の出どころ。
    pub(super) discards: Sources,
    /// 呼び出しの深さごとの番号。局所の変数の名前を分ける。
    pub(super) frame: usize,
    pub(super) steps: usize,
    /// 翻訳器が読み出しを落とすかを決めきれない式があった。
    pub(super) doubt: bool,
}

impl Machine<'_> {
    /// 宣言した変数の初めの値。
    pub(super) fn declare(&mut self, name: &str, cells: Vec<Cell>) {
        let mut cells = cells;
        for cell in &mut cells {
            cell.absorb(&self.control);
        }
        let key = self.key(name);
        self.env.insert(key, cells);
    }

    /// 条件で道を分ける。
    fn branch(&mut self, condition: &Expr, then: &[Statement], other: &[Statement], alive: bool) -> bool {
        let condition = at_or(&self.value(condition), 0);
        match condition.known {
            Some(Known::Bool(true)) => return self.run(then, alive),
            Some(Known::Bool(false)) => return self.run(other, alive),
            Some(_) => self.doubt = true,
            None => {}
        }
        let held = self.control.clone();
        let exits = (self.exits.broke.is_some(), self.exits.continued.is_some(), self.exits.returned.is_some(), self.discards.len());
        self.control.extend(condition.sources);
        let start = self.env.clone();
        let first = self.run(then, alive);
        let after = core::mem::replace(&mut self.env, start);
        let second = self.run(other, alive);
        let rest = core::mem::take(&mut self.env);
        let joined = met(first.then_some(after), second.then_some(rest));
        // 一方の道が出ていくなら、残りの文も条件で決まる。
        if first && second && exits == (self.exits.broke.is_some(), self.exits.continued.is_some(), self.exits.returned.is_some(), self.discards.len()) {
            self.control = held;
        }
        let alive = joined.is_some();
        self.env = joined.absent(Absent::NotFound, Env::new());
        alive
    }

    /// 繰り返し。出口の分かる間は展開し、分かれたら値が変わらなくなるまで合わせる。
    fn looped(&mut self, body: &[Statement]) -> bool {
        let control = self.control.clone();
        let outer_broke = self.exits.broke.take();
        let outer_continued = self.exits.continued.take();
        let mut left: Path = None;
        let mut head = core::mem::take(&mut self.env);
        let mut rounds = 0_usize;
        loop {
            self.env = head.clone();
            let alive = self.run(body, true);
            let end = alive.then(|| core::mem::take(&mut self.env));
            let next = met(end, self.exits.continued.take());
            let broke = self.exits.broke.take();
            // 抜けるかが値で決まらない回が続くなら、そこから値を合わせる。
            rounds = rounds.saturating_add(1);
            let joining = rounds > UNROLLED;
            left = met(left, broke);
            let Some(next) = next else { break };
            let new = if joining { met(Some(head.clone()), Some(next)) } else { Some(next) };
            let Some(new) = new else { break };
            if joining && new == head {
                break;
            }
            head = new;
            if self.steps >= STEPS {
                self.doubt = true;
                break;
            }
        }
        self.exits.broke = outer_broke;
        self.exits.continued = outer_continued;
        if self.exits.returned.is_none() {
            self.control = control;
        }
        let alive = left.is_some();
        self.env = left.absent(Absent::NotFound, Env::new());
        alive
    }

    /// 文を順に実行する。次の文へ進むかを返す。
    pub(super) fn run(&mut self, statements: &[Statement], mut alive: bool) -> bool {
        for statement in statements {
            if !alive || self.doubt {
                break;
            }
            self.steps = self.steps.saturating_add(1);
            if self.steps > STEPS {
                self.doubt = true;
            }
            match statement {
                Statement::Declare(name, kind, value) => {
                    let cells = match value {
                        Some(value) => self.value(value),
                        // 繰り返しの初めの回の印は偽。
                        None if name.starts_with("again") => vec![Cell::constant(Known::Bool(false))],
                        // 書かない `int` と `bool` は 0 (guest/gl2undef)。小数は書く前に読むシェーダーを読まない。
                        None => {
                            let zero = if kind.base() == Kind::Int {
                                Known::Int(0)
                            } else if kind.base() == Kind::Bool {
                                Known::Bool(false)
                            } else {
                                Known::Opaque
                            };
                            vec![Cell::constant(zero); usize::from(kind.components())]
                        }
                    };
                    self.declare(name, cells);
                }
                Statement::Array(name, kind, length) => {
                    let width = usize::from(kind.components()).saturating_mul(usize::from(*length));
                    self.declare(name, vec![Cell::constant(Known::Opaque); width]);
                }
                Statement::Assign(target, value) => {
                    let value = self.value(value);
                    self.store(target, &value);
                }
                Statement::Return(_) => {
                    let env = self.env.clone();
                    self.exits.returned = met(self.exits.returned.take(), Some(env));
                    alive = false;
                }
                Statement::Break => {
                    let env = self.env.clone();
                    self.exits.broke = met(self.exits.broke.take(), Some(env));
                    alive = false;
                }
                Statement::Continue => {
                    let env = self.env.clone();
                    self.exits.continued = met(self.exits.continued.take(), Some(env));
                    alive = false;
                }
                Statement::Discard => {
                    let control = self.control.clone();
                    self.discards.extend(control);
                    alive = false;
                }
                Statement::Invoke(called, arguments, written, _) => alive = self.invoke(called, arguments, written),
                Statement::Block(inner) => alive = self.run(inner, alive),
                Statement::If(condition, then, other) => alive = self.branch(condition, then, other, alive),
                Statement::Loop(inner) => alive = self.looped(inner),
            }
        }
        alive
    }
}

/// 段を実行して、位置か色と、`passed` の varying と、`discard` に届く出どころを集める。決めきれなければ `None`。
pub(super) fn outputs(shader: &Shader, uniforms: &[Uniform], passed: &[Vec<u8>]) -> Option<Outputs> {
    let mut machine = Machine { shader, uniforms, env: Env::new(), exits: Exits::default(), control: Sources::new(), discards: Sources::new(), frame: 0, steps: 0, doubt: false };
    for global in &shader.globals {
        // 配列の varying の出力は、要素を一つずつ書くので、初めに全ての要素を置く。
        let array = global.variable.length.is_some() && global.storage == Storage::Varying && shader.stage == Stage::Vertex;
        if array || matches!(global.storage, Storage::Private | Storage::Constant) {
            let prefix = if array { "o.v_" } else { "g_" };
            let name = spelled(prefix, &global.variable.name);
            let width = usize::from(global.variable.kind.components()).saturating_mul(global.variable.length.map(usize::from).absent(Absent::NotFound, 1));
            let cells = match &global.value {
                Some(value) => machine.value(value),
                None => vec![Cell::constant(Known::Opaque); width],
            };
            machine.declare(&name, cells);
        }
    }
    if shader.stage == Stage::Vertex && shader.coords != 0 {
        let width = usize::from(Kind::Vec4.components()).saturating_mul(usize::from(shader.coords));
        machine.declare("o.gl_TexCoord", vec![Cell::constant(Known::Opaque); width]);
    }
    let alive = machine.run(&shader.body, true);
    let end = alive.then(|| core::mem::take(&mut machine.env));
    let mut sources = machine.discards.clone();
    if let Some(env) = met(end, machine.exits.returned.take()) {
        let mut names = vec!["o.gl_Position".to_owned(), "o_color".to_owned()];
        names.extend(passed.iter().map(|name| carried(name)));
        for name in names {
            if let Some(cells) = env.get(&name) {
                sources.extend(gathered(cells));
            }
        }
    }
    (!machine.doubt).then_some(Outputs { sources })
}
