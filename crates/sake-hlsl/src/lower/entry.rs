//! 入口の関数を落とし、容器の中身を作る。

use sake_num::{Absent, OrAbsent as _};
use crate::numbers::{short, small};
use crate::Refusal;
use sake_ordered::{BTreeMap, BTreeSet};
use std::rc::Rc;

use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Semantic, Shape, Type};
use crate::options::PLAIN;
use crate::tree::{Home, Program, Variable};
use crate::usage::{Usage, Word};
use crate::lower::attribute::Spot;
use crate::lower::build::Builder;
use crate::lower::code::{Base, Cell, Copies, Step, Target as To};
use crate::lower::convert::{Sort, sort};
use crate::lower::flow::{Env, Path};
use crate::lower::precise::Precise;
use crate::lower::semantic::{self, Role};
use crate::lower::signature::{Element, Rows, Target};
use sake_shader::validate::Stage;
use crate::lower::storage::{GLOBALS, PARAMETERS, WRITTEN};
use crate::lower::{Lower, Note, Wrote, Stuck, clean, join, layout, output};
mod running;
use running::{blank};
pub(crate) use running::{lower};
pub(super) use running::{touched};
mod signing;
use signing::{seats, signatures};

/// 落とせなかった訳。
#[derive(Clone, Debug)]
pub(crate) enum Failed {
    /// 誤り。
    Wrong(Vec<Note>),
    /// 実機で確かめていない形。
    Refused(Refusal),
}

/// 入口の関数を落とすための指定。
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ask<'a> {
    /// 対象。
    pub(crate) target: Target,
    /// 入口の関数の名前。
    pub(crate) entry: &'a [u8],
    /// 指定の無い行列を横に置く。
    pub(crate) row: bool,
    /// 資源の区画に書く旗。
    pub(crate) flags: u32,
    /// 容器を使う相手。
    pub(crate) reader: crate::Reader,
}

/// 落とした入口の関数。
pub(super) struct Lowered<'a> {
    /// プログラム。
    pub(super) program: &'a Program,
    /// 指定。
    pub(super) ask: Ask<'a>,
    /// 命令。
    pub(super) steps: Vec<Step>,
    /// 書かれた表。
    pub(super) table: Vec<[u32; 4]>,
    /// 入力。
    pub(super) inputs: Vec<Element>,
    /// 出力。
    pub(super) outputs: Vec<Element>,
    /// `cbuffer` に置いた変数。
    pub(super) seats: BTreeMap<usize, (usize, u32)>,
    /// 添え字で読み書きする並びの、番号とレジスタの数。
    pub(super) arrays: Vec<(usize, u32)>,
    /// `earlydepthstencil`
    pub(super) early: bool,
}

/// 変数 `own` の値を置く定数の入れ物の番号。`given` は、入口の引数か。
///
/// # 契約
/// - 拒む: 定数に値を置かない変数なら `None`
/// - 後: 変数 `own` の値を置く定数の入れ物の番号 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Variable, bool) -> Option<usize>)]
fn block(own: &Variable, given: bool) -> Option<usize> {
    let block = match own.home {
        Home::Global(block) => (!own.usage.has(Word::Static) && !own.usage.has(Word::Group)).then(|| match block {
            Some(block) => block.saturating_add(WRITTEN),
            None => GLOBALS,
        }),
        Home::Parameter => (given && own.usage.has(Word::Uniform)).then_some(PARAMETERS),
        Home::Local | Home::This => None,
    };
    block.filter(|_| !layout::holds(&own.kind))
}

impl Lower<'_> {
    /// 入口の関数の引数に、入力を置く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 入口の関数の引数に、入力を置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Rows) -> Result<(), Stuck>)]
    fn fed(&mut self, inputs: &Rows) -> Result<(), Stuck> {
        let program = self.program;
        let parameters = program.functions.get(self.entry).map(|own| own.parameters.clone()).absent_with(Absent::PastEnd, Vec::new);
        for number in parameters {
            let own = self.variable(number)?.clone();
            if own.usage.has(Word::Uniform) && !layout::holds(&own.kind) {
                continue;
            }
            let mut cells = if layout::holds(&own.kind) {
                (0..layout::count(&own.kind)).map(|at| Cell::new(Base::Thing(number, short(at)))).collect()
            } else {
                self.unset(None, &own.kind)
            };
            for row in inputs.all.iter().chain(inputs.twins.iter().map(|own| &own.1)).filter(|row| row.owner == Some(number)) {
                for (lane, &at) in row.cells.iter().enumerate() {
                    let lane = row.first.saturating_add(small(lane));
                    if let Some(slot) = cells.get_mut(at) {
                        *slot = Cell::new(match row.role {
                            Role::Special(kind) => Base::Special(kind),
                            Role::Plain | Role::Named(_) | Role::Color => Base::Input(row.register.ok_or(Stuck::Refused(Refusal::LostValue))?, lane),
                        });
                    }
                }
            }
            self.place(number, cells)?;
        }
        Ok(())
    }

    /// 出力の行 `own` の持ち主の名前: 引数か、入口の関数。
    ///
    /// # 契約
    /// - 後: 出力の行 `own` の持ち主の名前: 引数か、入口の関数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, &Element) -> String)]
    fn titled(&self, own: &Element) -> String {
        let name = match own.owner {
            Some(number) => self.program.variables.get(number).map(|own| &own.name),
            None => self.program.functions.get(self.entry).map(|own| &own.name),
        };
        name.map(|name| String::from_utf8_lossy(name).into_owned()).absent_with(Absent::Omitted, String::new)
    }

    /// どの道でも書かなかった成分のある、必ず書く出力の誤り。無ければ何もしない。
    ///
    /// # 契約
    /// - 後: どの道でも書かなかった成分のある、必ず書く出力の誤り。無ければ何もしない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> ())]
    fn required(&mut self) {
        let short = self.outputs.iter().zip(&self.wrote).find(|(own, wrote)| own.role.required() && own.mask() & !wrote.all != 0);
        if let Some((own, _)) = short {
            let text = format!("Output variable {} contains a system-interpreted value ({}) which must be written in every execution path of the shader.  Unconditional initialization may help.", self.titled(own), own.title());
            self.wrong(own.place, "X4580", text);
        }
    }

    /// 入口の関数を抜ける前に、出力を書く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 入口の関数を抜ける前に、出力を書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Result<(), Stuck>)]
    pub(super) fn finish(&mut self, result: &[Cell]) -> Result<(), Stuck> {
        let mut told: Vec<Option<usize>> = Vec::new();
        for (row, own) in self.outputs.iter().enumerate() {
            let all = match own.owner {
                None => result.to_vec(),
                Some(number) => {
                    let spot = self.home(number)?;
                    self.load(&spot)
                }
            };
            let cells: Vec<Cell> = own.cells.iter().filter_map(|&at| all.get(at)).copied().collect();
            let found = self.unwritten(&cells);
            if let Some(slot) = self.wrote.get_mut(row) {
                slot.all |= found.all.wrapping_shl(u32::from(own.first));
                slot.vague |= found.vague.wrapping_shl(u32::from(own.first));
            }
            if usize::try_from(found.all.count_ones()) != Ok(cells.len()) && told.last() != Some(&own.owner) {
                told.push(own.owner);
                let text = format!("Output value '{}' is not completely initialized", self.titled(own));
                self.notes.push(Note { wrong: false, ..Note::wrong(own.place, "X3578", text) });
            }
            let cells = if crate::lower::convert::sort(own.scalar) == Sort::Bool { self.logic(&cells) } else { cells };
            let target = match own.role.special() {
                Some(kind) => To::Special(kind),
                None => To::Output(own.register.ok_or(Stuck::Refused(Refusal::LostValue))?),
            };
            let mut groups: Vec<Vec<(u8, Cell)>> = Vec::new();
            for (lane, cell) in cells.into_iter().enumerate().filter(|(_, cell)| !cell.vacant()) {
                let lane = own.first.saturating_add(small(lane));
                match groups.iter_mut().find(|group| group.first().is_some_and(|first| first.1.mates(cell))) {
                    Some(group) => group.push((lane, cell)),
                    None => groups.push(vec![(lane, cell)]),
                }
            }
            for group in groups {
                self.build.steps.push(Step::Do(join::written(target.clone(), &group)));
            }
        }
        Ok(())
    }
}

/// 命令を軽くする。
///
/// # 契約
/// - 後: 命令を軽くする @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Vec<Step>, &[Copies], bool) -> ())]
fn eased(steps: &mut Vec<Step>, holes: &[Copies], narrow: bool) {
    clean::fill(steps, holes);
    clean::still(steps);
    clean::sweep(steps, narrow);
    clean::signs(steps);
    clean::sweep(steps, narrow);
    clean::fuse(steps);
    clean::clamp(steps);
    clean::sweep(steps, narrow);
    crate::lower::pack::pack(steps, narrow);
    join::early(steps);
    join::coalesce(steps);
    crate::lower::pack::pack(steps, narrow);
    clean::direct(steps);
    clean::gather(steps);
    clean::copies_first(steps);
}

/// 初めの値の語。書かれた値だけでなければ無い。
///
/// # 契約
/// - 拒む: 書かれた値だけでなければ `None`
/// - 後: 初めの値の語 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Program, usize, &BTreeMap<usize, (usize, u32)>, Ask) -> Option<Vec<u32>>)]
pub(super) fn initial(program: &Program, number: usize, seats: &BTreeMap<usize, (usize, u32)>, ask: Ask<'_>) -> Option<Vec<u32>> {
    let own = program.variables.get(number)?;
    let arrays = BTreeMap::new();
    let mut lower = blank(program, ask, 0, seats, &arrays, &[], own.place);
    let cells = lower.started(&own.kind, own.initial.as_deref()).ok().flatten()?;
    let (size, _) = layout::extent(&own.kind, ask.row);
    let mut words = vec![0; usize::try_from(size.div_ceil(4)).ok()?];
    let truths: Vec<bool> = layout::leaves(&own.kind).into_iter().map(|own| own.map(sort) == Some(Sort::Bool)).collect();
    for (((slot, lane), from), truth) in layout::packed(&own.kind, 0, ask.row).into_iter().zip(turned(&own.kind)).zip(truths) {
        let cell = cells.get(from)?;
        let at = usize::try_from(slot.checked_mul(4)?.checked_add(u32::from(lane))?).ok()?;
        let word = cell.as_word()?;
        *words.get_mut(at)? = if truth && word != 0 { u32::MAX } else { word };
    }
    Some(words)
}

/// 初めの値の並びでの、成分ごとの番号。行列は縦に並ぶ。
///
/// # 契約
/// - 後: 初めの値の並びでの、成分ごとの番号。行列は縦に並ぶ @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type) -> Vec<usize>)]
fn turned(kind: &Type) -> Vec<usize> {
    let mut made: Vec<usize> = Vec::new();
    let mut push = |own: Vec<usize>| {
        let from = made.len();
        made.extend(own.into_iter().map(|at| from.saturating_add(at)));
    };
    match &kind.kind {
        Kind::Number(number) => push(match number.shape {
            Shape::Matrix(rows, columns) => {
                (0..rows).flat_map(|row| (0..columns).map(move |column| usize::from(column.saturating_mul(rows).saturating_add(row)))).collect()
            }
            Shape::One | Shape::Vector(_) => (0..usize::from(number.shape.size())).collect(),
        }),
        Kind::Struct(own) => own.members().iter().for_each(|member| push(turned(&member.kind))),
        Kind::Array(element, count) => (0..*count).for_each(|_| push(turned(element))),
        Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) => {}
    }
    made
}

/// `cbuffer` の番号ごとの、読んだレジスタと成分と、番号で選んで読むか。
pub(super) type Constants = BTreeMap<usize, Vec<(u32, u8, bool)>>;
