//! 置き場を読み書きする。
use super::*;

/// そのまま並ぶ置き場。
///
/// # 契約
/// - 後: そのまま並ぶ置き場 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(usize) -> Vec<Address>)]
pub(super) fn straight(width: usize) -> Vec<Address> {
    (0..width).map(|at| (short(at), 0)).collect()
}

/// 構造体 `kind` の要素 `at` の、最初の成分と成分の数。
///
/// # 契約
/// - 後: 構造体 `kind` の要素 `at` の、最初の成分と成分の数 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type, usize) -> (usize, usize))]
pub(in crate::lower) fn member(kind: &Type, at: usize) -> (usize, usize) {
    let members = kind.as_struct().map(|own| own.members()).absent(Absent::Omitted, &[][..]);
    let from = members.iter().take(at).map(|member| layout::count(&member.kind)).sum();
    (from, members.get(at).map(|member| layout::count(&member.kind)).absent(Absent::PastEnd, 0))
}

/// 型 `kind` の、選び出す番号 `at` の成分。
///
/// # 契約
/// - 後: 型 `kind` の、選び出す番号 `at` の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
#[flux_rs::spec(fn(&Type, u8) -> usize)]
pub(in crate::lower) fn picked(kind: &Type, at: u8) -> usize {
    match kind.kind {
        Kind::Number(number) => match number.shape {
            Shape::Matrix(_, columns) => usize::from((at >> 2).saturating_mul(columns).saturating_add(at & 3)),
            Shape::One => 0,
            Shape::Vector(_) => usize::from(at),
        },
        Kind::Void | Kind::Null | Kind::Text | Kind::Object(_) | Kind::Struct(_) | Kind::Array(..) => usize::from(at),
    }
}

impl Lower<'_> {
    /// 置き場 `spot` の今の値。
    ///
    /// # 契約
    /// - 後: 置き場 `spot` の今の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &Spot) -> Vec<Cell>)]
    pub(in crate::lower) fn load(&mut self, spot: &Spot) -> Vec<Cell> {
        let index = spot.index.map(|cell| self.build.index(cell));
        match spot.root {
            Root::Variable(number) => {
                let cells = self.env.get(&number);
                spot.map
                    .iter()
                    .map(|&(at, _)| {
                        let at = host_len(at);
                        cells.and_then(|cells| cells.get(at)).copied().absent(Absent::NotFound, Cell::new(Base::Lost))
                    })
                    .collect()
            }
            Root::Constant(block) => {
                spot.map.iter().map(|&(slot, lane)| Cell::new(Base::Constant(block, slot, lane, index))).collect()
            }
            Root::Table(_) => spot.map.iter().map(|&(slot, lane)| Cell::new(Base::Table(slot, lane, index))).collect(),
            Root::Array(array) => self.fetched(array, &spot.map, index),
        }
    }

    /// 並び `array` から読む。レジスタごとに1つの値になる。
    ///
    /// # 契約
    /// - 後: 並び `array` から読む。レジスタごとに1つの値になる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, usize, &[Address], Option<(usize, u8)>) -> Vec<Cell>)]
    pub(super) fn fetched(&mut self, array: usize, map: &[Address], index: Option<(usize, u8)>) -> Vec<Cell> {
        let mut made: Vec<(u32, usize, Vec<u8>)> = Vec::new();
        for &(slot, lane) in map {
            match made.iter_mut().find(|own| own.0 == slot) {
                Some(own) if own.2.contains(&lane) => {}
                Some(own) => own.2.push(lane),
                None => made.push((slot, 0, vec![lane])),
            }
        }
        for own in &mut made {
            let value = self.build.value(own.2.len(), false);
            own.1 = value;
            let out = Out { target: Target::Value(value), lanes: crate::lower::build::whole(own.2.len()) };
            let sources = vec![own.2.iter().map(|&lane| Cell::new(Base::Table(own.0, lane, None))).collect()];
            self.build.steps.push(Step::Do(Inst {
                precise: self.build.exact,
                op: Op::MOV,
                saturate: false,
                outs: [Some(out), None],
                sources,
                fetch: None,
                array: Some((array, own.0, index)),
            }));
        }
        map.iter()
            .map(|(slot, lane)| {
                let own = made.iter().find(|own| own.0 == *slot);
                own.and_then(|own| Some(Cell::new(Base::Lane(own.1, u8::try_from(own.2.iter().position(|at| at == lane)?).ok()?))))
                    .absent(Absent::NotFound, Cell::new(Base::Lost))
            })
            .collect()
    }

    /// 置き場 `spot` に書く。
    ///
    /// # 契約
    /// - 拒む: 文に誤りがあるか、実機で確かめていない形なら `Err`
    /// - 後: 置き場 `spot` に書く @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    #[flux_rs::spec(fn(&mut Self, &Spot, &[Cell]) -> Result<(), Stuck>)]
    pub(in crate::lower) fn store(&mut self, spot: &Spot, cells: &[Cell]) -> Result<(), Stuck> {
        match spot.root {
            Root::Variable(number) => {
                let own = self.env.get_mut(&number).ok_or(Stuck::Wrong)?;
                for (&(at, _), &cell) in spot.map.iter().zip(cells) {
                    if let Some(slot) = usize::try_from(at).ok().and_then(|at| own.get_mut(at)) {
                        *slot = cell;
                    }
                }
                Ok(())
            }
            Root::Array(array) => {
                let index = spot.index.map(|cell| self.build.index(cell));
                let mut rows: Vec<(u32, Vec<(u8, Cell)>)> = Vec::new();
                for (&(slot, lane), &cell) in spot.map.iter().zip(cells) {
                    if cell.vacant() {
                        continue;
                    }
                    match rows.iter_mut().find(|own| own.0 == slot && own.1.first().is_some_and(|first| first.1.mates(cell))) {
                        Some(own) => own.1.push((lane, cell)),
                        None => rows.push((slot, vec![(lane, cell)])),
                    }
                }
                for (slot, own) in rows {
                    let lanes = own.iter().enumerate().map(|(at, &(lane, _))| (lane, small(at))).collect();
                    let out = Out { target: Target::Array(array, slot, index), lanes };
                    let sources = vec![own.iter().map(|&(_, cell)| cell).collect()];
                    self.build.steps.push(Step::Do(Inst {
                        precise: self.build.exact,
                        op: Op::MOV,
                        saturate: false,
                        outs: [Some(out), None],
                        sources,
                        fetch: None,
                        array: None,
                    }));
                }
                Ok(())
            }
            // 表は読むだけ。番号で書く並びは、番号で引く並びにして読み直す。Windows の翻訳器の並べ方はこれと
            // 違うので、ゲストに渡す容器では断る。
            Root::Table(number) if self.reader == crate::options::Reader::Machine => Err(Stuck::Array(number)),
            Root::Constant(_) | Root::Table(_) => Err(Stuck::Refused(Refusal::ConstantWrite)),
        }
    }

    /// 決まっていない番号 `index` の成分。`cells` は `width` 個ずつの要素の並び。
    ///
    /// # 契約
    /// - 後: 決まっていない番号 `index` の成分。`cells` は `width` 個ずつの要素の並び @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, &[Cell], usize, Cell, bool) -> Vec<Cell>)]
    pub(in crate::lower) fn selected(&mut self, cells: &[Cell], width: usize, index: Cell, real: bool) -> Vec<Cell> {
        let count = cells.len().checked_div(width).absent(Absent::DividedByZero, 0);
        if real && count <= 4 {
            let rows = [[0x3f80_0000, 0, 0, 0], [0, 0x3f80_0000, 0, 0], [0, 0, 0x3f80_0000, 0], [0, 0, 0, 0x3f80_0000]];
            let first = self.build.tabled(rows.get(..count).absent(Absent::PastEnd, &rows));
            let at = self.build.index(index);
            let op = match count {
                2 => Op::DP2,
                3 => Op::DP3,
                _ => Op::DP4,
            };
            let unit: Vec<Cell> =
                (0..count).map(|lane| Cell::new(Base::Table(first, small(lane), Some(at)))).collect();
            return (0..width)
                .flat_map(|lane| {
                    let own: Vec<Cell> = cells.iter().skip(lane).step_by(width.max(1)).copied().collect();
                    self.build.joined(op, 1, &[&own, &unit])
                })
                .collect();
        }
        let mut answer = Cell::part(cells, 0, width);
        for at in 1..count {
            let from = at.saturating_mul(width);
            let own = Cell::part(cells, from, width);
            let same = self.build.each(Op::IEQ, &[&[index], &[Cell::word(short(at))]]);
            answer = self.build.each(Op::MOVC, &[&same, &own, &answer]);
        }
        answer
    }
}

impl Spot {
    /// `from` 番目から `width` 個の成分。
    ///
    /// # 契約
    /// - 後: `from` 番目から `width` 個の成分 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, usize, usize) -> Self)]
    pub(in crate::lower) fn part(&self, from: usize, width: usize) -> Self {
        Self { root: self.root.clone(), map: self.map.iter().skip(from).take(width).copied().collect(), index: self.index }
    }
}
