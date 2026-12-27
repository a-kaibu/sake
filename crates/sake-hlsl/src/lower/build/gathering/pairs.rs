//! 二つずつ寄せる組み立て。
use super::*;

/// 成分がそのまま並ぶ写し方。
///
/// # 契約
/// - 後: 成分がそのまま並ぶ写し方 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(usize) -> Vec<(u8, u8)>)]
pub(in crate::lower) fn whole(width: usize) -> Vec<(u8, u8)> {
    (0..width).map(|lane| (small(lane), small(lane))).collect()
}

/// 1つのレジスタから読めない時に、集めるのに要る命令の数。読めれば 0。
///
/// # 契約
/// - 後: 1つのレジスタから読めない時に、集めるのに要る命令の数。読めれば 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Cell]) -> usize)]
pub(in crate::lower::build) fn scattered(cells: &[Cell]) -> usize {
    let mut firsts: Vec<Cell> = Vec::new();
    for &cell in cells.iter().filter(|cell| cell.lane().is_none() || !cell.bare()) {
        if !firsts.iter().any(|own| own.mates(cell)) {
            firsts.push(cell);
        }
    }
    if mixed(cells) == 0 { 0 } else { firsts.len() }
}

/// 1度に読めない成分の組の数。1度に読めれば 0。
///
/// # 契約
/// - 後: 1度に読めない成分の組の数。1度に読めれば 0 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Cell]) -> usize)]
pub(in crate::lower::build) fn mixed(cells: &[Cell]) -> usize {
    let mut firsts: Vec<Cell> = Vec::new();
    for &cell in cells {
        if !firsts.iter().any(|own| own.mates(cell)) {
            firsts.push(cell);
        }
    }
    if firsts.len() > 1 { firsts.len() } else { 0 }
}

/// 全部の引数が1つのレジスタから読める成分どうしの組。
///
/// # 契約
/// - 後: 全部の引数が1つのレジスタから読める成分どうしの組 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&[Vec<Cell>]) -> Vec<Vec<usize>>)]
pub(in crate::lower::build) fn grouped(lanes: &[Vec<Cell>]) -> Vec<Vec<usize>> {
    let mut groups: Vec<Vec<usize>> = Vec::new();
    for (at, own) in lanes.iter().enumerate() {
        let mate = groups.iter_mut().find(|group| {
            group.first().and_then(|&first| lanes.get(first)).is_some_and(|first| first.iter().zip(own).all(|(left, right)| left.mates(*right)))
        });
        match mate {
            Some(group) => group.push(at),
            None => groups.push(vec![at]),
        }
    }
    groups
}

impl Builder {
    /// 符号や絶対値の付かない、同じビットの成分にする。
    ///
    /// # 契約
    /// - 後: 符号や絶対値の付かない、同じビットの成分にする @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell]) -> Vec<Cell>)]
    pub(in crate::lower) fn bits(&mut self, cells: &[Cell]) -> Vec<Cell> {
        if cells.iter().all(|cell| cell.bare()) { cells.to_vec() } else { {
            let lanes: Vec<Vec<Cell>> = cells.iter().map(|&cell| vec![cell]).collect();
            lanes.chunks(4).flat_map(|part| self.packed(Op::MOV, part)).collect()
        } }
    }

    /// 成分ごとではない命令。答えは `width` 個の成分の値。
    ///
    /// # 契約
    /// - 後: 成分ごとではない命令。答えは `width` 個の成分の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, usize, &[&[Cell]]) -> Vec<Cell>)]
    pub(in crate::lower) fn joined(&mut self, op: Op, width: usize, arguments: &[&[Cell]]) -> Vec<Cell> {
        let sources: Vec<Vec<Cell>> = arguments.iter().map(|all| self.gathered(all)).collect();
        let key = (op, self.saturate, self.exact, sources.clone());
        if let Some(found) = self.find(&key) {
            return found;
        }
        let value = self.value(width, false);
        self.done(op, value, whole(width), sources);
        let cells = Self::lanes(value, width);
        for lane in 0..small(width) {
            self.origins.insert((value, lane), (op, key.3.concat()));
        }
        self.remember(key, cells.clone());
        cells
    }

    /// 書き先が2つの、成分ごとの命令。
    ///
    /// # 契約
    /// - 後: 書き先が2つの、成分ごとの命令 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Op, &[&[Cell]]) -> [Vec<Cell>; 2])]
    pub(in crate::lower) fn pair(&mut self, op: Op, arguments: &[&[Cell]]) -> [Vec<Cell>; 2] {
        let width = arguments.iter().map(|all| all.len()).max().absent(Absent::Empty, 0);
        let mut answers = [Vec::new(), Vec::new()];
        if let Some(made) = crate::lower::constant::pair(op, arguments, width) {
            return made;
        }
        for from in (0..width).step_by(4) {
            let count = width.saturating_sub(from).min(4);
            let sources: Vec<Vec<Cell>> = arguments
                .iter()
                .map(|all| {
                    let own: Vec<Cell> =
                        (from..from.saturating_add(count)).map(|at| Cell::spread(all, at)).collect();
                    self.gathered(&own)
                })
                .collect();
            let key = (op, false, self.exact, sources.clone());
            let cells = self.find(&key).absent_with(Absent::NotFound, || {
                let (first, second) = (self.value(count, false), self.value(count, false));
                let outs = [first, second].map(|value| Some(Out { target: Target::Value(value), lanes: whole(count) }));
                self.steps.push(Step::Do(Inst { op, precise: self.exact, saturate: false, outs, sources, fetch: None, array: None }));
                let cells: Vec<Cell> = Self::lanes(first, count).into_iter().chain(Self::lanes(second, count)).collect();
                self.remember(key, cells.clone());
                cells
            });
            let [first, second] = &mut answers;
            first.extend(cells.iter().take(count));
            second.extend(cells.iter().skip(count));
        }
        answers
    }
}
