//! 決まっていない値の出所と、それを使った所の誤り。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeSet;

use sake_shader::preprocess::Place;
use crate::numbers::short;
use crate::tree::{Expr, Node};
use crate::kinds::Type;
use crate::lower::code::{Base, Cell, Step};
use crate::lower::{Lower, Stuck, clean, layout};

/// 決まっていない値の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nature {
    /// 写すだけなら誤りにならない。
    Loose,
    /// 写す命令が残っても誤り。
    Strict,
    /// どの要素も決まっていない並びの要素。
    Vague,
}

/// 決まっていない値の出所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Lack {
    /// 元の変数。
    variable: Option<usize>,
    /// 種類。
    nature: Nature,
    /// 変数から初めに読んだ所。
    first: Option<Place>,
    /// 計算に使った所。
    second: Option<Place>,
}

/// 出力の行の成分の印。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Wrote {
    /// 書いた扱いになる成分。
    pub(super) all: u8,
    /// そのうち、決まっていない並びの要素を写したので、命令の無い成分。
    pub(super) vague: u8,
}

/// 並び `kind` か。物の並びは含まない。
///
/// # 契約
/// - 後: 並び `kind` か。物の並びは含まない @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: 型の確かめを通ったどの式でも
#[flux_rs::spec(fn(&Type) -> bool)]
fn listed(kind: &Type) -> bool {
    kind.as_array().is_some() && kind.innermost().as_object().is_none()
}

impl Lower<'_> {
    /// 出所 `own` の、決まっていない成分。
    ///
    /// # 契約
    /// - 後: 出所 `own` の、決まっていない成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Lack) -> Cell)]
    fn lacking(&mut self, own: Lack) -> Cell {
        let at = self.lacks.iter().position(|one| *one == own).absent_with(Absent::NotFound, || {
            self.lacks.push(own);
            self.lacks.len().saturating_sub(1)
        });
        Cell::new(Base::Unset(at))
    }

    /// 成分 `cell` の出所。決まっていれば無い。
    ///
    /// # 契約
    /// - 拒む: 決まっていれば `None`
    /// - 後: 成分 `cell` の出所 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, Cell) -> Option<Lack>)]
    fn lack(&self, cell: Cell) -> Option<Lack> {
        let Base::Unset(at) = cell.base else { return None };
        self.lacks.get(at).copied()
    }

    /// 決まっていない成分 `cell` の出所を `turn` で変える。決まっていれば変えない。
    ///
    /// # 契約
    /// - 後: 決まっていない成分 `cell` の出所を `turn` で変える。決まっていれば変えない @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Cell, _) -> Cell)]
    fn traced(&mut self, cell: Cell, turn: impl FnOnce(&mut Lack)) -> Cell {
        let Some(mut own) = self.lack(cell) else { return cell };
        turn(&mut own);
        self.lacking(own)
    }

    /// 変数 `variable` の、決まっていない成分だけの値。
    ///
    /// # 契約
    /// - 後: 変数 `variable` の、決まっていない成分だけの値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Option<usize>, &Type) -> Vec<Cell>)]
    pub(super) fn unset(&mut self, variable: Option<usize>, kind: &Type) -> Vec<Cell> {
        let own = self.lacking(Lack { variable, nature: Nature::Loose, first: None, second: None });
        vec![own; layout::count(kind)]
    }

    /// 今の計算で、値 `cells` を写す。
    ///
    /// # 契約
    /// - 後: 今の計算で、値 `cells` を写す @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>) -> Vec<Cell>)]
    pub(super) fn passed(&mut self, cells: Vec<Cell>) -> Vec<Cell> {
        let place = self.current;
        cells.into_iter().map(|cell| self.traced(cell, |own| own.first = own.first.or(Some(place)))).collect()
    }

    /// 今の計算で使う値 `cells`。
    ///
    /// # 契約
    /// - 後: 今の計算で使う値 `cells` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>) -> Vec<Cell>)]
    pub(super) fn used(&mut self, cells: Vec<Cell>) -> Vec<Cell> {
        let place = self.current;
        let turn = |own: &mut Lack| {
            own.first = own.first.or(Some(place));
            own.second = own.second.or(Some(place));
        };
        cells.into_iter().map(|cell| self.traced(cell, turn)).collect()
    }

    /// 今の計算で使う、式 `expr` の値。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 今の計算で使う、式 `expr` の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr) -> Result<Vec<Cell>, Stuck>)]
    pub(super) fn read(&mut self, expr: &Expr) -> Result<Vec<Cell>, Stuck> {
        let cells = self.eval(expr)?;
        Ok(self.used(cells))
    }

    /// 計算の答え `cells`。決まっていない成分が残れば、写すだけでも誤りにする。
    ///
    /// # 契約
    /// - 後: 計算の答え `cells`。決まっていない成分が残れば、写すだけでも誤りにする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>) -> Vec<Cell>)]
    pub(super) fn strict(&mut self, cells: Vec<Cell>) -> Vec<Cell> {
        let turn = |own: &mut Lack| if own.nature == Nature::Loose { own.nature = Nature::Strict };
        cells.into_iter().map(|cell| self.traced(cell, turn)).collect()
    }

    /// 並びの一部だけが決まっている時の、`place` で写した値 `cells`。
    ///
    /// # 契約
    /// - 後: 並びの一部だけが決まっている時の、`place` で写した値 `cells` @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, Vec<Cell>, Place) -> Vec<Cell>)]
    pub(super) fn torn(&mut self, cells: Vec<Cell>, place: Place) -> Vec<Cell> {
        if cells.iter().all(|cell| cell.vacant()) {
            return cells;
        }
        let turn = |own: &mut Lack| {
            if own.nature == Nature::Loose && own.first.is_none() {
                own.nature = Nature::Strict;
                own.first = Some(place);
            }
        };
        cells.into_iter().map(|cell| self.traced(cell, turn)).collect()
    }

    /// 式 `expr` で変数から読んだ値 `cells` に、並びの要素の出所を付ける。
    ///
    /// # 契約
    /// - 後: 式 `expr` で変数から読んだ値 `cells` に、並びの要素の出所を付ける @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &Expr, Vec<Cell>) -> Vec<Cell>)]
    pub(super) fn sourced(&mut self, expr: &Expr, cells: Vec<Cell>) -> Vec<Cell> {
        if !Self::hollow(&cells) {
            return cells;
        }
        if matches!(expr.node, Node::Variable(_)) {
            return if listed(&expr.kind) { self.torn(cells, expr.place) } else { cells };
        }
        let mut root = expr;
        let mut place = None;
        loop {
            if let Node::Index(own, _) = &root.node {
                if listed(&own.kind) && place.is_none() {
                    place = Some(root.place);
                }
                root = own;
            } else if let Node::Member(own, _) | Node::Pick(own, _) = &root.node {
                root = own;
            } else {
                break;
            }
        }
        let (Node::Variable(number), Some(place)) = (&root.node, place) else { return cells };
        if !listed(&root.kind) {
            return cells;
        }
        let whole = self.env.get(number).is_none_or(|all| all.iter().all(|cell| cell.vacant()));
        let turn = |own: &mut Lack| {
            if own.nature == Nature::Loose && own.first.is_none() {
                own.nature = if whole { Nature::Vague } else { Nature::Strict };
                own.first = (!whole).then_some(place);
            }
        };
        cells.into_iter().map(|cell| self.traced(cell, turn)).collect()
    }

    /// 変数 `number` の、どの成分も決まっていないか。
    ///
    /// # 契約
    /// - 後: 変数 `number` の、どの成分も決まっていないなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&Self, usize) -> bool)]
    pub(super) fn barren(&self, number: usize) -> bool {
        self.env.get(&number).is_some_and(|all| all.iter().all(|cell| cell.vacant()))
    }

    /// 出力に写す値 `cells` のうち、書いた扱いになる成分。
    ///
    /// # 契約
    /// - 後: 出力に写す値 `cells` のうち、書いた扱いになる成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Wrote)]
    pub(super) fn unwritten(&mut self, cells: &[Cell]) -> Wrote {
        let mut made = Wrote::default();
        for (lane, &cell) in cells.iter().enumerate() {
            let bit = 1_u8.wrapping_shl(short(lane));
            let nature = self.lack(cell).map(|own| own.nature);
            made.all |= if nature == Some(Nature::Loose) { 0 } else { bit };
            made.vague |= if nature == Some(Nature::Vague) { bit } else { 0 };
            if matches!(nature, Some(Nature::Strict | Nature::Vague)) {
                self.lost.push(cell);
            }
        }
        made
    }

    /// 残った命令 `steps` が決まっていない値を使えば、誤りを書く。
    ///
    /// # 契約
    /// - 後: 残った命令 `steps` が決まっていない値を使えば、誤りを書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&mut Self, &[Step]) -> ())]
    pub(super) fn judged(&mut self, steps: &[Step]) {
        let mut found: BTreeSet<usize> = BTreeSet::new();
        let lost = self.lost.clone();
        let mut see = |cell: Cell| {
            if let Base::Unset(at) = cell.base {
                found.insert(at);
            }
        };
        lost.iter().copied().for_each(&mut see);
        let mut operated: BTreeSet<usize> = BTreeSet::new();
        clean::walk(steps, &mut |step| {
            let copied = matches!(step, Step::Copy(_));
            for cell in if copied { Vec::new() } else { clean::sources(step) } {
                see(cell);
                if let Base::Unset(at) = cell.base {
                    operated.insert(at);
                }
            }
        });
        let mut all: Vec<(usize, Lack)> = found.into_iter().filter_map(|at| Some((at, *self.lacks.get(at)?))).collect();
        all.sort_by_key(|&(at, own)| (own.variable, at));
        let mut told: Vec<Option<usize>> = Vec::new();
        for (at, own) in all {
            let place = own.first.absent(Absent::Omitted, self.current);
            if own.nature == Nature::Vague {
                self.warn(place, "X4000", "use of potentially uninitialized variable ((unknown))".to_owned());
                if operated.contains(&at) {
                    self.wrong(own.second.absent(Absent::Omitted, place), "X4575", "reading uninitialized value".to_owned());
                }
                continue;
            }
            if told.contains(&own.variable) {
                continue;
            }
            told.push(own.variable);
            let name = own.variable.and_then(|number| self.program.variables.get(number)).map(|own| own.name.clone()).absent_with(Absent::PastEnd, Vec::new);
            let text = format!("variable '{}' used without having been completely initialized", String::from_utf8_lossy(&name));
            self.wrong(place, "X4000", text);
        }
    }

    /// 決まっていない成分があるか。
    ///
    /// # 契約
    /// - 後: 決まっていない成分があるなら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 型の確かめを通ったどの式でも
    #[flux_rs::spec(fn(&[Cell]) -> bool)]
    pub(super) fn hollow(cells: &[Cell]) -> bool {
        cells.iter().any(|cell| cell.vacant())
    }
}
