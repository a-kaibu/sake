//! 大きさごとの準備と、字への当てはめ。

use super::*;

impl<'a> Machine<'a> {
    /// 表 `program` (em の単位 `upm`) を大きさ `size` で準備する: 関数を読み、CVT に大きさを掛け、prep を実行する。
    ///
    /// # 契約
    /// - 拒む: 大きさか em の単位が 0 か、集まりに無い命令か、値の足りない命令か、溢れがあれば `None`
    /// - 後: prep の終わりの CVT・記憶域・影の区域・描き方の状態。向きと基準の点と区域は始まりの値 @test(the_programs_of_the_gothic_run_at_every_size)
    #[must_use]
    pub fn prepared(program: Program<'a>, upm: u16, size: Ppem, raster: Raster) -> Option<Machine<'a>> {
        let ppem = Pair { wide: i64::from(size.wide), tall: i64::from(size.tall) };
        let (largest, upm) = (ppem.wide.max(ppem.tall), i64::from(upm));
        let ratio = Pair { wide: scaled(ppem.wide, ONE, largest)?, tall: scaled(ppem.tall, ONE, largest)? };
        let units = program.controls.as_chunks::<2>().0.iter().map(|word| i64::from(i16::from_be_bytes(*word)));
        let controls = units.map(|units| scaled(units, largest.checked_mul(PIXEL)?, upm)).collect::<Option<Vec<i64>>>()?;
        let mut machine = Machine {
            ppem,
            ratio,
            upm,
            set: program.set,
            functions: BTreeMap::new(),
            controls,
            storage: vec![0; usize::from(program.storage)],
            twilight: vec![Knot::default(); usize::from(program.twilight).checked_add(PHANTOMS)?],
            stack: Vec::new(),
            state: State::START,
            prepared: State::START,
            scan_control: 0,
            scan_type: 0,
            control: 0,
            knots: Vec::new(),
            ends: Vec::new(),
            left: LONGEST,
            composite: false,
            raster,
            glyph: None,
        };
        machine.start(State::START);
        machine.run(program.functions, 0)?;
        machine.start(State::START);
        machine.run(program.prepare, 0)?;
        machine.prepared = if machine.control & 2 == 0 { machine.state.restarted() } else { State::START };
        Some(machine)
    }

    /// 一つの命令の列を状態 `state` から始める。
    #[flux_rs::spec(fn(&mut Self, State))]
    pub(super) fn start(&mut self, state: State) {
        self.stack.clear();
        self.state = state;
        self.left = LONGEST;
    }

    /// 輪郭 `contours` と送り幅の両端 `sides` (em の単位の横の座標) に大きさを掛け、グリフの命令 `code` を実行した輪郭。
    ///
    /// 送り幅の両端は、輪郭の点の次の二つの点 (OpenType の仕様の phantom points) として命令が動かせる。命令を実行する前に画素の境に丸める。
    /// その次の縦の二つの点は、横書きの送り幅に使わないので 0 に置く。
    ///
    /// # 契約
    /// - 拒む: 集まりに無い命令か、値の足りない命令か、無い点・輪郭・CVT・関数の番号か、溢れがあれば `None`
    /// - 後: 輪郭ごとの今の座標。グリフの命令を実行しない大きさでは大きさを掛けただけの座標 @test(the_hinted_outline_is_that_of_freetype)
    #[flux_rs::spec(fn(&mut Self, &[Vec<OutlinePoint>], [i64; 2], &[u8]) -> Option<Vec<Vec<Point>>>)]
    pub fn fit(&mut self, contours: &[Vec<OutlinePoint>], sides: [i64; 2], code: &'a [u8]) -> Option<Vec<Vec<Point>>> {
        let per_pixel = Pair { wide: self.ppem.wide.checked_mul(PIXEL)?, tall: self.ppem.tall.checked_mul(PIXEL)? };
        self.knots.clear();
        self.ends.clear();
        for contour in contours {
            for point in contour {
                let units = Pair { wide: i64::from(point.x), tall: i64::from(point.y) };
                let first = Pair { wide: scaled(units.wide, per_pixel.wide, self.upm)?, tall: scaled(units.tall, per_pixel.tall, self.upm)? };
                self.knots.push(Knot { units, first, now: first, touched: Pair::default(), on: point.on });
            }
            self.ends.push(self.knots.len());
        }
        for units in sides {
            let first = scaled(units, per_pixel.wide, self.upm)?;
            let now = match self.raster {
                Raster::Bilevel | Raster::Grayscale => scaled(first, 1, PIXEL)?.checked_mul(PIXEL)?,
                Raster::ClearType(_) | Raster::Natural => Machine::fine_side(first)?,
            };
            let along = |wide: i64| Pair { wide, tall: 0 };
            self.knots.push(Knot { units: along(units), first: along(first), now: along(now), touched: Pair::default(), on: true });
        }
        self.knots.extend([Knot::default(); 2]);
        self.composite = false;
        self.hinted(code)
    }

    /// 置いた点にグリフの命令 `code` を実行した輪郭。命令が CVT と記憶域と影の区域に書いた値は、次の字に残さない。
    pub(super) fn hinted(&mut self, code: &'a [u8]) -> Option<Vec<Vec<Point>>> {
        if self.control & 1 == 0 {
            let (controls, storage, twilight) = (self.controls.clone(), self.storage.clone(), self.twilight.clone());
            self.start(self.prepared);
            self.glyph = self.starting_glyph();
            let ran = self.run(code, 0).and_then(|()| self.adjust_across());
            self.glyph = None;
            self.controls = controls;
            self.storage = storage;
            self.twilight = twilight;
            ran?;
        }
        let mut fitted = Vec::with_capacity(self.ends.len());
        let mut from = 0;
        for &end in &self.ends {
            fitted.push(self.knots.get(from..end)?.iter().map(|knot| Point { x: knot.now.wide, y: knot.now.tall, on: knot.on }).collect());
            from = end;
        }
        Some(fitted)
    }

    /// 最後に実行したグリフの、送り幅の両端の今の横の座標。
    #[must_use]
    pub const fn ends_of_advance(&self) -> Option<[i64; 2]> {
        let [.., start, end, _, _] = self.knots.as_slice() else { return None };
        Some([start.now.wide, end.now.wide])
    }
}
