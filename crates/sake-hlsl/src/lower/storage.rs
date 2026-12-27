//! 変数の置き場と、その読み書き。

use crate::numbers::{short, small};
use sake_num::{Absent, OrAbsent as _, host_len};
use crate::Refusal;
use sake_shader::preprocess::Place;
use crate::kinds::{Kind, Shape, Type};
use crate::tree::{Expr, Home, Initial, Node, Variable};
use crate::usage::Word;
use crate::lower::convert::sort;
use crate::lower::code::{Base, Cell, Inst, Op, Out, Step, Target};
use crate::lower::layout::{self, Address};
use crate::lower::{Lower, Stuck};
mod access;
use access::{straight};
pub(super) use access::{member, picked};

/// 置き場の元。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Root {
    /// 変数の番号。成分ごとに今の値を持つ。
    Variable(usize),
    /// `cbuffer` の番号。
    Constant(usize),
    /// 変数の値が全て書かれた数のときに置いた、即値の表。番号は変数。
    Table(usize),
    /// 添え字で読み書きする並びの番号。
    Array(usize),
}

/// 式の指す置き場。
#[derive(Clone, Debug)]
pub(super) struct Spot {
    /// 元。
    root: Root,
    /// 成分ごとの置き場。
    map: Vec<Address>,
    /// 足すレジスタの番号。
    index: Option<Cell>,
}

/// `cbuffer` の番号: 名前の無い大域の変数。
pub(super) const GLOBALS: usize = 0;
/// `cbuffer` の番号: 入口の関数の `uniform` の引数。
pub(super) const PARAMETERS: usize = 1;
/// `cbuffer` の番号: 書かれた `cbuffer` の始まり。
pub(super) const WRITTEN: usize = 2;

impl Lower<'_> {
    /// 変数 `number`。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 変数の今の値の成分。外から値を決める変数なら `cbuffer` を読む成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, usize) -> Result<&Variable, Stuck>)]
    pub(super) fn variable(&self, number: usize) -> Result<&Variable, Stuck> {
        self.program.variables.get(number).ok_or(Stuck::Wrong)
    }

    /// 変数 `number` の置き場。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 変数 `number` の置き場 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<Spot, Stuck>)]
    pub(super) fn home(&mut self, number: usize) -> Result<Spot, Stuck> {
        if let Some(seat) = self.seats.get(&number) {
            let row = self.row;
            let (block, start) = *seat;
            let map = layout::packed(&self.variable(number)?.kind, start, row);
            return Ok(Spot { root: Root::Constant(block), map, index: None });
        }
        if let Some(&(array, _)) = self.arrays.get(&number) {
            let (map, _) = layout::spread(&self.variable(number)?.kind, 0);
            return Ok(Spot { root: Root::Array(array), map, index: None });
        }
        self.awake(number)?;
        let width = self.env.get(&number).map(Vec::len).absent(Absent::NotFound, 0);
        Ok(Spot { root: Root::Variable(number), map: straight(width), index: None })
    }

    /// 変数 `number` に値がまだ無ければ、初めの値を入れる。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 変数 `number` に値がまだ無ければ、初めの値を入れる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, usize) -> Result<(), Stuck>)]
    fn awake(&mut self, number: usize) -> Result<(), Stuck> {
        if self.env.contains_key(&number) {
            return Ok(());
        }
        let own = self.variable(number)?;
        let (kind, initial, home, fixed) = (own.kind.clone(), own.initial.clone(), own.home, own.usage.has(Word::Static));
        let width = layout::count(&kind);
        if layout::holds(&kind) && matches!(home, Home::Global(_)) {
            let cells = (0..width).map(|at| Cell::new(Base::Thing(number, short(at)))).collect();
            self.env.insert(number, cells);
            return Ok(());
        }
        if own.usage.has(Word::Group) {
            return Err(Stuck::Refused(Refusal::GroupShared));
        }
        let rest = if fixed { Cell::word(0) } else { Cell::at(&self.unset(Some(number), &kind), 0) };
        let cells = self.started(&kind, initial.as_deref())?.absent_with(Absent::Omitted, || vec![rest; width]);
        self.env.insert(number, cells);
        Ok(())
    }

    /// 型 `kind` の変数の、書かれた初めの値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 型 `kind` の変数の、書かれた初めの値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Type, Option<&Initial>) -> Result<Option<Vec<Cell>>, Stuck>)]
    pub(super) fn started(&mut self, kind: &Type, initial: Option<&Initial>) -> Result<Option<Vec<Cell>>, Stuck> {
        Ok(match initial {
            Some(Initial::One(expr)) => {
                self.current = crate::reader::span(self.current, expr.place);
                let cells = self.eval(expr)?;
                Some(if expr.kind.as_array().is_some() { cells } else { self.passed(cells) })
            }
            Some(Initial::List(all)) => {
                let wanted = layout::leaves(kind);
                let mut cells = Vec::new();
                for one in all {
                    let own = self.eval(one)?;
                    let pairs: Vec<_> = layout::leaves(&one.kind)
                        .into_iter()
                        .zip(wanted.iter().skip(cells.len()))
                        .map(|(from, to)| from.map(sort).zip(to.map(sort)))
                        .collect();
                    cells.extend(self.recast(&own, &pairs));
                }
                Some(cells)
            }
            Some(Initial::States) | None => None,
        })
    }

    /// 式 `expr` の指す置き場。値しか無い式なら無い。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`。値しか無い式なら `Ok(None)`
    /// - 後: 式 `expr` の指す置き場 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Option<Spot>, Stuck>)]
    pub(super) fn spot(&mut self, expr: &Expr) -> Result<Option<Spot>, Stuck> {
        match &expr.node {
            Node::Variable(number) => self.home(*number).map(Some),
            Node::Member(own, at) => {
                let Some(spot) = self.spot(own)? else { return Ok(None) };
                let (from, width) = member(&own.kind, *at);
                Ok(Some(spot.part(from, width)))
            }
            Node::Pick(own, cells) => {
                let Some(mut spot) = self.spot(own)? else { return Ok(None) };
                spot.map = cells.iter().filter_map(|&at| spot.map.get(picked(&own.kind, at)).copied()).collect();
                Ok(Some(spot))
            }
            Node::Index(own, at) => {
                if own.kind.as_object().is_some() {
                    return Ok(None);
                }
                let Some(spot) = self.spot(own)? else { return Ok(None) };
                let outer = core::mem::replace(&mut self.current, expr.place);
                let index = Cell::at(&self.read(at)?, 0);
                self.current = outer;
                let width = layout::count(&expr.kind);
                match index.as_word() {
                    Some(value) => {
                        self.bounded(own, value, expr.place)?;
                        let from = host_len(value).saturating_mul(width);
                        Ok(Some(spot.part(from, width)))
                    }
                    None => self.moved(spot, own, index, width, expr.place),
                }
            }
            Node::Literal(_) | Node::Loose(_) | Node::Text | Node::Null | Node::Mips(_) | Node::Level(..) | Node::Unary(..) | Node::Step { .. } | Node::Binary(..) | Node::Assign(..) | Node::Modify(..) | Node::Choose(..) | Node::Comma(..) | Node::Convert(_) | Node::Build(_) | Node::Call(..) | Node::Send(..) | Node::Intrinsic(..) | Node::Method(..) => Ok(None),
        }
    }

    /// 決まっていない番号 `index` で選んだ置き場。レジスタの番号で選べなければ無い。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`。レジスタの番号で選べなければ `Ok(None)`
    /// - 後: 決まっていない番号 `index` で選んだ置き場 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, Spot, &Expr, Cell, usize, Place) -> Result<Option<Spot>, Stuck>)]
    fn moved(&mut self, spot: Spot, own: &Expr, index: Cell, width: usize, place: Place) -> Result<Option<Spot>, Stuck> {
        let spot = match spot.root {
            Root::Variable(number) if own.kind.as_array().is_some() => match self.tabled(&spot, &own.kind) {
                Some(spot) => spot,
                None => return Err(if own.kind.innermost().as_object().is_some() {
                    self.wrong(place, "X3512", "sampler array index must be a literal expression".to_owned())
                } else {
                    Stuck::Array(number)
                }),
            },
            Root::Variable(_) => return Ok(None),
            Root::Constant(_) | Root::Table(_) | Root::Array(_) => spot,
        };
        let first = spot.part(0, width);
        let second = spot.part(width, width);
        let stride = match (first.map.first(), second.map.first()) {
            (Some(&(low, _)), Some(&(high, _))) => high.saturating_sub(low),
            (_, _) => 0,
        };
        let even = first.map.iter().zip(&second.map).all(|(low, high)| low.1 == high.1 && low.0.checked_add(stride) == Some(high.0));
        if second.map.is_empty() && !first.map.is_empty() {
            return Ok(Some(first));
        }
        if !even || stride == 0 {
            return Ok(None);
        }
        let own = self.build.each(Op::IMUL, &[&[index], &[Cell::word(stride)]]);
        let sum = match first.index {
            Some(before) => self.build.each(Op::IADD, &[&[before], &own]),
            None => own,
        };
        Ok(Some(Spot { index: sum.first().copied(), ..first }))
    }

    /// 全部の成分が書かれた値なら、表に置く。
    ///
    /// # 契約
    /// - 拒む: 当てはまるものが無ければ `None`
    /// - 後: 全部の成分が書かれた値なら、表に置く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Spot, &Type) -> Option<Spot>)]
    fn tabled(&mut self, spot: &Spot, kind: &Type) -> Option<Spot> {
        let Root::Variable(number) = spot.root else { return None };
        let cells = self.env.get(&number)?;
        let words: Option<Vec<u32>> =
            spot.map.iter().map(|&(at, _)| cells.get(usize::try_from(at).ok()?).and_then(|cell| cell.as_word())).collect();
        let (map, count) = layout::spread(kind, 0);
        let mut rows = vec![[0; 4]; usize::try_from(count).ok()?];
        for (&(row, lane), word) in map.iter().zip(words?) {
            *rows.get_mut(usize::try_from(row).ok()?)?.get_mut(usize::from(lane))? = word;
        }
        let first = self.build.tabled(&rows);
        let map = map.into_iter().map(|(row, lane)| (row.saturating_add(first), lane)).collect();
        Some(Spot { root: Root::Table(number), map, index: None })
    }
}
