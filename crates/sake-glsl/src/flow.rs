//! 値を書く前の変数を読むシェーダーを断る。言語では値が不定で、実機の翻訳器は式の畳み方で違う値にする
//! (guest/gl2undef: 小数は非数のように伝わるが、`x * 0.0` や片方の道だけの代入は畳んで消す)。
//! `int` と `bool` はどの道も書いていなければ 0 なので、そのまま読む。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;

use crate::Refused;
use crate::functions::mangled;
use crate::kind::Kind;
use crate::tree::{Expr, Function, Node, Passing, Place, Shader, Statement, Storage};
use crate::expression::spelled;

/// 成分一つの書かれ方。
#[derive(Clone, Copy, PartialEq, Eq)]
struct Lane {
    /// どの道でも書いた。
    must: bool,
    /// どれかの道で書いた。
    may: bool,
}

const UNWRITTEN: Lane = Lane { must: false, may: false };
const WRITTEN: Lane = Lane { must: true, may: true };

/// 調べている変数。配列は全体で一つの成分にする。
#[derive(Clone, PartialEq, Eq)]
struct Held {
    floating: bool,
    array: bool,
    lanes: Vec<Lane>,
}

impl Held {
    fn new(kind: Kind, array: bool) -> Self {
        let width = if array { 1 } else { usize::from(kind.components()) };
        Held { floating: kind.base() == Kind::Float, array, lanes: vec![UNWRITTEN; width] }
    }

    fn readable(&self, lane: usize) -> bool {
        let lane = self.lanes.get(lane).copied().absent(Absent::PastEnd, WRITTEN);
        // 配列はどこかに書いた後なら読む。
        lane.must || (self.array && lane.may) || (!self.floating && !lane.may)
    }
}

type State = BTreeMap<String, Held>;

/// 二つの道の合わさる所。
fn joined(one: Option<State>, two: Option<State>) -> Option<State> {
    let (mut one, two) = match (one, two) {
        (Some(one), Some(two)) => (one, two),
        (one, two) => return one.or(two),
    };
    for (name, held) in two {
        match one.get_mut(&name) {
            Some(kept) => {
                for (lane, other) in kept.lanes.iter_mut().zip(&held.lanes) {
                    *lane = Lane { must: lane.must && other.must, may: lane.may || other.may };
                }
            }
            // 片方の道だけで宣言した変数は、後では見えない。
            None => {
                one.insert(name, held);
            }
        }
    }
    Some(one)
}

/// `xyzw` の字の成分の番号。
const fn lane_of(letter: char) -> usize {
    match letter {
        'y' => 1,
        'z' => 2,
        'w' => 3,
        _ => 0,
    }
}

/// 呼び出しを展開して読む文の数の上限。
const STEPS: u32 = 100_000;

/// 関数か繰り返しの出口。
#[derive(Default)]
struct Exits {
    returned: Option<State>,
    broken: Option<State>,
    continued: Option<State>,
}

struct Flow<'a> {
    functions: &'a [Function],
    steps: u32,
}

impl Flow<'_> {
    fn all(state: &State, name: &str) -> Result<(), Refused> {
        match state.get(name) {
            Some(held) if !(0..held.lanes.len()).all(|lane| held.readable(lane)) => Err(Refused::Unassigned),
            _ => Ok(()),
        }
    }

    /// 式の読む変数を調べる。
    fn read(state: &State, value: &Expr) -> Result<(), Refused> {
        match &value.node {
            Node::Literal(_) => Ok(()),
            Node::Name(name) => Self::all(state, name),
            // 変数の成分の取り出しは、取り出す成分だけを読む。
            Node::Pick(one, letters) => {
                let held = if let Node::Name(name) = &one.node { state.get(name) } else { None };
                match held {
                    Some(held) if letters.chars().all(|letter| held.readable(lane_of(letter))) => Ok(()),
                    Some(_) => Err(Refused::Unassigned),
                    None => Self::read(state, one),
                }
            }
            Node::Element(array, index) => {
                Self::all(state, array)?;
                Self::read(state, index)
            }
            Node::Negate(one) | Node::Not(one) => Self::read(state, one),
            Node::Sample(_, one, level) => {
                Self::read(state, one)?;
                if let Some(level) = level {
                    Self::read(state, level)?;
                }
                Ok(())
            }
            Node::Binary(_, left, right) => {
                Self::read(state, left)?;
                Self::read(state, right)
            }
            Node::Select(condition, then, other) => [condition, then, other].into_iter().try_for_each(|part| Self::read(state, part)),
            Node::Build(parts) | Node::Call(_, parts) | Node::Columns(parts) | Node::Componentwise(parts) | Node::Invoke(_, parts, _) => parts.iter().try_for_each(|part| Self::read(state, part)),
        }
    }

    /// `name` の成分 `picked` (空なら全て) に `lanes` の書かれ方を置く。
    fn write(state: &mut State, name: &str, picked: &str, lanes: &[Lane]) {
        let Some(held) = state.get_mut(name) else { return };
        let targets: Vec<usize> = if held.array || picked.is_empty() { (0..held.lanes.len()).collect() } else { picked.chars().map(lane_of).collect() };
        for (at, target) in targets.into_iter().enumerate() {
            let from = lanes.get(at).copied().absent(Absent::PastEnd, WRITTEN);
            if let Some(lane) = held.lanes.get_mut(target) {
                // 配列の要素の代入は、前に書いた所を残す。
                *lane = if held.array { Lane { must: lane.must || from.must, may: lane.may || from.may } } else { from };
            }
        }
    }

    /// 書き込み先の式に `lanes` の書かれ方を置く。
    fn written(state: &mut State, target: &Expr, lanes: &[Lane]) {
        if let Node::Name(name) | Node::Element(name, _) = &target.node {
            Self::write(state, name, "", lanes);
        } else if let Node::Pick(whole, letters) = &target.node
            && let Node::Name(name) = &whole.node
        {
            Self::write(state, name, letters, lanes);
        }
    }

    /// 呼び出し。大域の変数を引き継いで中身を読み、書き込み先の引数に結果を戻す。
    fn invoke(&mut self, state: &mut State, called: &str, parts: &[Expr]) -> Result<(), Refused> {
        let found = self.functions.iter().enumerate().find(|(at, function)| mangled(*at, &function.name) == called);
        let Some((_, function)) = found else { return Ok(()) };
        let mut inner = State::new();
        for (name, held) in state.iter() {
            if name.starts_with("g_") {
                inner.insert(name.clone(), held.clone());
            }
        }
        let mut outs = Vec::new();
        let given = function.result.map(|kind| (Passing::Out, crate::lower::GIVEN.to_owned(), kind, false));
        let params = function.params.iter().map(|parameter| (parameter.passing, spelled("l_", &parameter.variable.name), parameter.variable.kind, parameter.variable.length.is_some()));
        for ((passing, name, kind, array), argument) in params.chain(given).zip(parts) {
            if passing != Passing::Out {
                Self::read(state, argument)?;
            }
            if passing == Passing::Out {
                inner.insert(name.clone(), Held::new(kind, array));
            }
            if passing != Passing::In {
                outs.push((name, argument));
            }
        }
        // 中身の無い関数の呼び出しはリンクに失敗するので、書き込み先は書いたものとする。
        let Some(body) = &function.body else {
            for (_, argument) in outs {
                Self::written(state, argument, &[]);
            }
            return Ok(());
        };
        let mut exits = Exits::default();
        let end = self.run(body, Some(inner), &mut exits)?;
        let Some(mut end) = joined(end, exits.returned) else { return Ok(()) };
        for (name, argument) in outs {
            let lanes = end.get(&name).map(|held| held.lanes.clone()).absent(Absent::NotFound, Vec::new());
            Self::written(state, argument, &lanes);
        }
        end.retain(|name, _| name.starts_with("g_"));
        state.extend(end);
        Ok(())
    }

    /// 繰り返し。二回目からの読みは前の回の書き込みも受けるので、入口の状態が変わらなくなるまで読む。
    fn looped(&mut self, body: &[Statement], entry: State, exits: &mut Exits) -> Result<Option<State>, Refused> {
        let mut head = entry;
        loop {
            let mut inner = Exits::default();
            let end = self.run(body, Some(head.clone()), &mut inner)?;
            exits.returned = joined(exits.returned.take(), inner.returned);
            let again = joined(Some(head.clone()), joined(end, inner.continued)).absent(Absent::NotFound, State::new());
            if again == head {
                return Ok(inner.broken);
            }
            head = again;
        }
    }

    /// 文の並び。行き着かなければ `None`。
    fn run(&mut self, statements: &[Statement], mut state: Option<State>, exits: &mut Exits) -> Result<Option<State>, Refused> {
        for statement in statements {
            let Some(mut now) = state.take() else { break };
            self.steps = self.steps.checked_add(1).filter(|&steps| steps <= STEPS).ok_or(Refused::Syntax)?;
            state = match statement {
                Statement::Declare(name, kind, value) => {
                    let mut held = Held::new(*kind, false);
                    if let Some(value) = value {
                        Self::read(&now, value)?;
                        held.lanes.fill(WRITTEN);
                    }
                    // 繰り返しの足す変数は、初めに偽を読む。
                    if !name.starts_with("again") {
                        now.insert(name.clone(), held);
                    }
                    Some(now)
                }
                Statement::Array(name, kind, _) => {
                    now.insert(name.clone(), Held::new(*kind, true));
                    Some(now)
                }
                Statement::Assign(Place { name, element, picked, .. }, value) => {
                    Self::read(&now, value)?;
                    if let Some(index) = element {
                        Self::read(&now, index)?;
                    }
                    Self::write(&mut now, name, picked, &[]);
                    Some(now)
                }
                Statement::Return(value) => {
                    if let Some(value) = value {
                        Self::read(&now, value)?;
                    }
                    exits.returned = joined(exits.returned.take(), Some(now));
                    None
                }
                Statement::Invoke(called, parts, _, _) => {
                    self.invoke(&mut now, called, parts)?;
                    Some(now)
                }
                Statement::Block(inner) => self.run(inner, Some(now), exits)?,
                Statement::If(condition, then, other) => {
                    Self::read(&now, condition)?;
                    let then = self.run(then, Some(now.clone()), exits)?;
                    let other = self.run(other, Some(now), exits)?;
                    joined(then, other)
                }
                Statement::Loop(inner) => self.looped(inner, now, exits)?,
                Statement::Discard => None,
                Statement::Break => {
                    exits.broken = joined(exits.broken.take(), Some(now));
                    None
                }
                Statement::Continue => {
                    exits.continued = joined(exits.continued.take(), Some(now));
                    None
                }
            };
        }
        Ok(state)
    }
}

/// `main` から読みうる変数が、全て値を書いた後に読まれるか。
pub(crate) fn assigned(shader: &Shader) -> Result<(), Refused> {
    let mut state = State::new();
    for global in &shader.globals {
        let variable = &global.variable;
        if global.storage == Storage::Private && global.value.is_none() {
            state.insert(spelled("g_", &variable.name), Held::new(variable.kind, variable.length.is_some()));
        }
    }
    let mut flow = Flow { functions: &shader.functions, steps: 0 };
    flow.run(&shader.body, Some(state), &mut Exits::default()).map(|_| ())
}

#[cfg(test)]
mod tests;
