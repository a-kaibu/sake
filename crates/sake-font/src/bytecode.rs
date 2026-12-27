//! TrueType のグリフの命令の実行: em の単位の輪郭を、横と縦の画素の大きさに合わせた 1/64 画素の輪郭にする。
//!
//! 命令は OpenType の仕様 (Microsoft Learn の TrueType の命令の一覧) に従う。輪郭を描くのは Windows の画素と確かめた命令
//! ([`Set::Drawn`]、msgothic.ttc の使うもの) だけの字で、送り幅は全ての命令 ([`Set::Whole`]) を実行して決める。
//! 横と縦の大きさが違うとき (CreateFont の幅の指定)、CVT は大きい方の大きさで持ち、小さい方の軸では大きさの比を掛けて読む。
//! その積の半端は 0 から遠い方へ丸める (guest/glyphwidths.golden の、横がちょうど縦の半分の大きさ)。
//! 大きさを掛けた座標の半端は上へ丸める (guest/glyphbold.golden の、命令で動かない `<`・`>`・`。` の画素)。

mod op;
mod round;
mod step;
mod subpixel;
mod vector;

pub use subpixel::{Compatible, Raster};
pub use self::op::Set;
use self::op::{Flow, Op};
use self::round::Round;
use self::vector::{UNIT, Vector, muldiv};
use super::cleartype::{Dropout, Point};
use super::ttf::{OutlinePoint, Part};
use sake_raster::division::floor_div;
use sake_ordered::BTreeMap;

/// 1 画素の座標の数 (26.6 の固定小数点)。
pub const PIXEL: i64 = 64;
/// 大きさの比の 1 (16.16 の固定小数点)。
const ONE: i64 = 1 << 16;
/// 呼び出しの深さの上限。
const DEEPEST: usize = 16;
/// 一つの字で実行する命令の数の上限 (繰り返しの呼び出しが終わらない並びを断る)。
const LONGEST: u32 = 1 << 20;

/// em の画素の数 (横と縦)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ppem {
    /// 横。
    pub wide: u32,
    /// 縦。
    pub tall: u32,
}

impl Ppem {
    /// 横と縦が同じ大きさの、画素の数。
    #[must_use]
    pub const fn square(self) -> Option<u32> {
        if self.wide == self.tall { Some(self.tall) } else { None }
    }
}

/// 軸の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Axis {
    /// 横 (命令の始まりの向き)。
    X,
    /// 縦。
    Y,
}

/// 横と縦の値の組。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Pair<T> {
    /// 横。
    wide: T,
    /// 縦。
    tall: T,
}

impl<T: Copy> Pair<T> {
    /// 向きの値。
    const fn along(self, axis: Axis) -> T {
        match axis {
            Axis::X => self.wide,
            Axis::Y => self.tall,
        }
    }

    /// 向きの値の場所。
    const fn along_mut(&mut self, axis: Axis) -> &mut T {
        match axis {
            Axis::X => &mut self.wide,
            Axis::Y => &mut self.tall,
        }
    }
}

/// `value` × `by` / `over` に最も近い整数 (半分は上へ)。
///
/// # 契約
/// - 拒む: `over` が正でないか、溢れれば `None`
/// - 後: 最も近い整数 (半分は大きい方) @kani(gdi_bytecode_scaled)
fn scaled(value: i64, by: i64, over: i64) -> Option<i64> {
    let doubled = value.checked_mul(by)?.checked_mul(2)?.checked_add(over)?;
    (over > 0).then(|| floor_div(doubled, over.saturating_mul(2)))
}

/// 字の点。
#[derive(Clone, Copy, Debug, Default)]
struct Knot {
    /// em の単位の座標。
    units: Pair<i64>,
    /// 大きさを掛けた元の座標。
    first: Pair<i64>,
    /// 命令で動かした今の座標。
    now: Pair<i64>,
    /// 命令が動かした軸。
    touched: Pair<bool>,
    /// 曲線の上の点か。
    on: bool,
}

/// フォントの命令の表。
#[derive(Clone, Copy, Debug)]
pub struct Program<'a> {
    /// fpgm: 関数の定義。
    pub functions: &'a [u8],
    /// prep: 大きさごとの準備。
    pub prepare: &'a [u8],
    /// cvt の FWORD の並び。
    pub controls: &'a [u8],
    /// 影の区域の点の数 (maxp の maxTwilightPoints)。
    pub twilight: u16,
    /// 記憶域の数 (maxp の maxStorage)。
    pub storage: u16,
    /// 実行する命令の集まり。
    pub set: Set,
}

/// 区域。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Zone {
    /// 影の区域 (0)。
    Twilight,
    /// 字の区域 (1)。
    Glyph,
}

/// 描き方の状態 (OpenType の仕様の graphics state)。
#[derive(Clone, Copy, Debug)]
struct State {
    /// 射影の向き。
    projection: Vector,
    /// 自由の向き。
    freedom: Vector,
    /// 元の輪郭を射影する向き。
    dual: Vector,
    /// 基準の点 rp0・rp1・rp2。
    references: [usize; 3],
    /// 区域 zp0・zp1・zp2。
    zones: [Zone; 3],
    /// SLOOP の回数。
    repeats: i64,
    /// 丸め方。
    round: Round,
    /// 最小の距離。
    minimum: i64,
    /// CVT に寄せる幅の上限。
    cut_in: i64,
    /// 一本の幅に寄せる幅の上限。
    single_cut_in: i64,
    /// 一本の幅。
    single: i64,
    /// CVT の符号を元の距離に合わせるか。
    auto_flip: bool,
    /// DELTA の大きさの基準。
    delta_base: i64,
    /// DELTA の幅の指数。
    delta_shift: i64,
}

impl State {
    /// 始まりの状態 (OpenType の仕様の既定の値)。
    const START: State = State {
        projection: Vector::X,
        freedom: Vector::X,
        dual: Vector::X,
        references: [0; 3],
        zones: [Zone::Glyph; 3],
        repeats: 1,
        round: Round::Grid,
        minimum: 64,
        cut_in: 68,
        single_cut_in: 0,
        single: 0,
        auto_flip: true,
        delta_base: 9,
        delta_shift: 3,
    };

    /// 向き・基準の点・区域・回数を始まりの値に戻した状態 (prep の設定のうち、字の命令に渡らないもの)。
    const fn restarted(self) -> State {
        State { projection: Vector::X, freedom: Vector::X, dual: Vector::X, references: [0; 3], zones: [Zone::Glyph; 3], repeats: 1, ..self }
    }
}

/// 一つの大きさの命令の実行の状態。
pub struct Machine<'a> {
    /// em の画素の数。
    ppem: Pair<i64>,
    /// 大きい方の em の画素の数に対する比 (16.16)。
    ratio: Pair<i64>,
    /// em の単位。
    upm: i64,
    /// 実行する命令の集まり。
    set: Set,
    /// 関数。
    functions: BTreeMap<i64, &'a [u8]>,
    /// CVT (大きい方の大きさの 1/64 画素)。
    controls: Vec<i64>,
    /// 記憶域。
    storage: Vec<i64>,
    /// 影の区域の点。
    twilight: Vec<Knot>,
    /// 積んだ値。
    stack: Vec<i64>,
    /// 今の描き方の状態。
    state: State,
    /// prep の終わりの状態 (字の命令の始まり)。
    prepared: State,
    /// 細い所を補う大きさの条件 (SCANCTRL)。
    scan_control: i64,
    /// 補い方 (SCANTYPE)。
    scan_type: i64,
    /// INSTCTRL の旗 (1: 字の命令を実行しない、2: prep の状態を使わない)。
    control: i64,
    /// 点 (輪郭の点、続いて送り幅の始まりと終わりと、縦の二つの点) と、輪郭ごとの終わりの次の点の番号。
    knots: Vec<Knot>,
    ends: Vec<usize>,
    /// 残りの命令の数。
    left: u32,
    /// 複合のグリフの全体の命令の実行中か (元の座標は大きさを掛けた後の値)。
    composite: bool,
    /// 向ける描き方。
    raster: Raster,
    /// ClearType の字の命令の実行中だけの状態。
    glyph: Option<subpixel::Glyph>,
}

/// 字の区域の、輪郭の点の後の点の数 (OpenType の仕様の phantom points)。
const PHANTOMS: usize = 4;

/// 命令の列の読み手。
struct Code<'a> {
    /// 列の全体。
    whole: &'a [u8],
    /// 残り。
    rest: &'a [u8],
    /// 命令の集まり。
    set: Set,
}

impl<'a> Code<'a> {
    /// 列 `whole` の始まり。
    const fn new(whole: &'a [u8], set: Set) -> Code<'a> {
        Code { whole, rest: whole, set }
    }

    /// 直前に読んだ 1 バイトの命令の位置から `offset` バイト先へ移る (JMPR・JROT・JROF)。
    ///
    /// # 契約
    /// - 拒む: 列の外へ移るなら `None`
    /// - 後: 移った位置から読む @test(the_jumps_count_from_their_own_place)
    fn jump(&mut self, offset: i64) -> Option<()> {
        let at = self.whole.len().checked_sub(self.rest.len())?.checked_sub(1)?;
        let to = usize::try_from(i64::try_from(at).ok()?.checked_add(offset)?).ok()?;
        self.rest = self.whole.get(to..)?;
        Some(())
    }

    /// 次のバイト。
    #[flux_rs::spec(fn(&mut Self) -> Option<u8>)]
    const fn byte(&mut self) -> Option<u8> {
        let Some((first, rest)) = self.rest.split_first() else { return None };
        self.rest = rest;
        Some(*first)
    }

    /// [`Flow::Push`] の値。
    ///
    /// # 契約
    /// - 拒む: 列が足りなければ `None`
    /// - 後: バイトは符号無し、語は符号付きのビッグエンディアンの値を並びの順に @test(the_pushed_words_are_signed)
    #[flux_rs::spec(fn(&mut Self, Option<u8>, bool) -> Option<Vec<i64>>)]
    fn pushed(&mut self, count: Option<u8>, wide: bool) -> Option<Vec<i64>> {
        let count = match count {
            Some(count) => count,
            None => self.byte()?,
        };
        let mut values = Vec::with_capacity(usize::from(count));
        for _ in 0..count {
            let high = self.byte()?;
            values.push(if wide { i64::from(i16::from_be_bytes([high, self.byte()?])) } else { i64::from(high) });
        }
        Some(values)
    }

    /// 実行しない命令 `op` の、列の中の値を読み飛ばす。
    ///
    /// # 契約
    /// - 拒む: 積む命令の値が足りなければ `None`
    /// - 後: 積む命令なら値の次、他はそのまま @test(the_functions_end_at_their_own_mark) @test(the_branches_nest)
    #[flux_rs::spec(fn(&mut Self, Op) -> Option<()>)]
    fn pass(&mut self, op: Op) -> Option<()> {
        if let Op::Flow(Flow::Push { count, wide }) = op {
            self.pushed(count, wide)?;
        }
        Some(())
    }

    /// 関数の本体: ENDF の前まで。
    ///
    /// # 契約
    /// - 拒む: ENDF が無いか、知らない命令があれば `None`
    /// - 後: 今の位置から、対の ENDF の前まで。位置は ENDF の次 @test(the_functions_end_at_their_own_mark)
        fn body(&mut self) -> Option<&'a [u8]> {
        let whole = self.rest;
        loop {
            let before = self.rest.len();
            let op = self.set.of(self.byte()?)?;
            if op == Op::Flow(Flow::End) {
                return whole.get(..whole.len().checked_sub(before)?);
            }
            self.pass(op)?;
        }
    }

    /// 偽の IF か、真の枝の終わりの ELSE から、実行を続ける位置へ飛ばす。
    ///
    /// # 契約
    /// - 拒む: 対の EIF が無いか、知らない命令があれば `None`
    /// - 後: 対の EIF か、`to_else` なら対の ELSE の次 @test(the_branches_nest)
    #[flux_rs::spec(fn(&mut Self, bool) -> Option<()>)]
    fn skip(&mut self, to_else: bool) -> Option<()> {
        let mut depth = 0u32;
        loop {
            let op = self.set.of(self.byte()?)?;
            if op == Op::Flow(Flow::If) {
                depth = depth.checked_add(1)?;
            } else if op == Op::Flow(Flow::Else) && depth == 0 && to_else {
                return Some(());
            } else if op == Op::Flow(Flow::EndIf) {
                let Some(outer) = depth.checked_sub(1) else { return Some(()) };
                depth = outer;
            }
            self.pass(op)?;
        }
    }
}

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
    fn start(&mut self, state: State) {
        self.stack.clear();
        self.state = state;
        self.left = LONGEST;
    }

    /// 細い所の標本の補い方。
    ///
    /// # 契約
    /// - 拒む: 大きさの他の条件 (SCANCTRL のビット 9 から 13) か、0 と 1 の他の SCANTYPE なら `None`
    /// - 後: SCANCTRL の条件に合えば SCANTYPE の補い方 (4 は ClearType の実行だけ)、合わなければ [`Dropout::Off`] @test(the_scan_control_follows_the_size)
    #[must_use]
    pub const fn dropout(&self) -> Option<Dropout> {
        let (most, conditions) = (self.scan_control & 0xFF, self.scan_control >> 8);
        let on = match conditions {
            0 => false,
            1 => most == 0xFF || self.ppem.tall <= most,
            _ => return None,
        };
        match self.scan_type {
            _ if !on => Some(Dropout::Off),
            0 => Some(Dropout::WithStubs),
            1 => Some(Dropout::WithoutStubs),
            4 if matches!(self.raster, Raster::ClearType(_)) => Some(Dropout::SmartWithStubs),
            _ => None,
        }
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
                Raster::Bilevel => scaled(first, 1, PIXEL)?.checked_mul(PIXEL)?,
                Raster::ClearType(_) => Machine::fine_side(first)?,
            };
            let along = |wide: i64| Pair { wide, tall: 0 };
            self.knots.push(Knot { units: along(units), first: along(first), now: along(now), touched: Pair::default(), on: true });
        }
        self.knots.extend([Knot::default(); 2]);
        self.composite = false;
        self.hinted(code)
    }

    /// 置いた点にグリフの命令 `code` を実行した輪郭。命令が CVT と記憶域と影の区域に書いた値は、次の字に残さない。
    fn hinted(&mut self, code: &'a [u8]) -> Option<Vec<Vec<Point>>> {
        if self.control & 1 == 0 {
            let (controls, storage, twilight) = (self.controls.clone(), self.storage.clone(), self.twilight.clone());
            self.start(self.prepared);
            if let Raster::ClearType(_) = self.raster {
                self.glyph = Some(subpixel::Glyph::starting(self.knots.len(), !self.composite));
            }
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

    /// 複合のグリフの部品 `part` の実行した輪郭 `contours` を、倍率を掛けて置いた輪郭。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 倍率の後に、大きさを掛けた位置 (部品が求めれば画素の境に丸める) を足した点 @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn placed(&self, contours: Vec<Vec<Point>>, part: &Part) -> Option<Vec<Vec<Point>>> {
        let (upm, size) = (self.upm, self.ppem);
        let Part { offset: [wide, tall], scale: [across, up], round, .. } = *part;
        let place = |offset: i16, ppem: i64| {
            let length = scaled(i64::from(offset), ppem.checked_mul(PIXEL)?, upm)?;
            if round { scaled(length, 1, PIXEL)?.checked_mul(PIXEL) } else { Some(length) }
        };
        let dx = match self.raster {
            Raster::ClearType(_) if round => Machine::fine_side(scaled(i64::from(wide), size.wide.checked_mul(PIXEL)?, upm)?)?,
            Raster::ClearType(_) | Raster::Bilevel => place(wide, size.wide)?,
        };
        let dy = place(tall, size.tall)?;
        let by = |value: i64, scale: i16| muldiv(value, i64::from(scale), UNIT);
        contours
            .into_iter()
            .map(|contour| contour.into_iter().map(|point| Some(Point { x: by(point.x, across)?.checked_add(dx)?, y: by(point.y, up)?.checked_add(dy)?, on: point.on })).collect())
            .collect()
    }

    /// 置いた部品の輪郭 `contours` (1/64 画素) に、複合のグリフの命令 `code` を実行した輪郭。`sides` は複合のグリフの送り幅の両端
    /// (em の単位)、`metrics` は USE_MY_METRICS の部品の両端 (1/64 画素)。
    ///
    /// # 契約
    /// - 拒む: [`Machine::fit`] の拒むものなら `None`
    /// - 後: 元の輪郭を置いた部品の座標とした、命令の実行の後の輪郭 @test(sake::guests dwgdiseg::the_default_host_matches_windows)
    #[must_use]
    pub fn join(&mut self, contours: &[Vec<Point>], sides: [i64; 2], metrics: Option<[i64; 2]>, code: &'a [u8]) -> Option<Vec<Vec<Point>>> {
        self.knots.clear();
        self.ends.clear();
        for contour in contours {
            for point in contour {
                let at = Pair { wide: point.x, tall: point.y };
                self.knots.push(Knot { units: at, first: at, now: at, touched: Pair::default(), on: point.on });
            }
            self.ends.push(self.knots.len());
        }
        let [start, end] = if let Some(ends) = metrics {
            ends
        } else {
            let [start, end] = sides;
            let rounded = |units: i64| scaled(scaled(units, self.ppem.wide.checked_mul(PIXEL)?, self.upm)?, 1, PIXEL)?.checked_mul(PIXEL);
            [rounded(start)?, rounded(end)?]
        };
        for wide in [start, end] {
            let at = Pair { wide, tall: 0 };
            self.knots.push(Knot { units: at, first: at, now: at, touched: Pair::default(), on: true });
        }
        self.knots.extend([Knot::default(); 2]);
        self.composite = true;
        self.hinted(code)
    }

    /// prep が INSTCTRL でこの大きさのグリフの命令を止めたか。
    ///
    /// # 契約
    /// - 後: INSTCTRL の旗の 1 が立てば真 @test(a_prep_can_turn_the_glyph_programs_off)
    #[must_use]
    pub const fn inhibits_glyph_programs(&self) -> bool {
        self.control & 1 != 0
    }

    /// 最後に [`Machine::fit`] したグリフの送り幅の画素の数。
    ///
    /// # 契約
    /// - 拒む: まだ [`Machine::fit`] していないか、溢れれば `None`
    /// - 後: 送り幅の両端の今の間隔に最も近い画素の数 @test(the_advance_ends_move_with_the_instructions)
    #[must_use]
    pub fn advance(&self) -> Option<i32> {
        let [.., start, end, _, _] = self.knots.as_slice() else { return None };
        i32::try_from(scaled(end.now.wide.checked_sub(start.now.wide)?, 1, PIXEL)?).ok()
    }

    /// 関数の本体を実行する。ClearType の字では、大きさごとに点をずらす関数の深さを数える。
    fn call(&mut self, body: &'a [u8], depth: usize) -> Option<()> {
        let deltas = u32::from(self.glyph.is_some() && subpixel::shifts_by_size(body));
        if let Some(glyph) = self.glyph.as_mut() {
            glyph.deltas = glyph.deltas.checked_add(deltas)?;
        }
        self.run(body, depth)?;
        if let Some(glyph) = self.glyph.as_mut() {
            glyph.deltas = glyph.deltas.checked_sub(deltas)?;
        }
        Some(())
    }

    /// 命令の列を終わりまで実行する。
    ///
    /// # 契約
    /// - 拒む: 集まりに無い命令か、値の足りない命令か、無い番号か、溢れか、[`DEEPEST`]・[`LONGEST`] を超える実行なら `None`
    /// - 後: 列の全ての命令の働き @test(the_hinted_outline_is_that_of_freetype)
    #[flux_rs::spec(fn(&mut Self, &[u8], usize) -> Option<()>)]
    fn run(&mut self, code: &'a [u8], depth: usize) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        let mut code = Code::new(code, self.set);
        while let Some(byte) = code.byte() {
            self.left = self.left.checked_sub(1)?;
            match self.set.of(byte)? {
                Op::Flow(Flow::Repeat) => {
                    let (function, times) = (self.pop()?, self.pop()?);
                    let body = *self.functions.get(&function)?;
                    for _ in 0..times {
                        self.left = self.left.checked_sub(1)?;
                        self.call(body, depth.checked_add(1)?)?;
                    }
                }
                Op::Flow(Flow::Call) => {
                    let function = self.pop()?;
                    let body = *self.functions.get(&function)?;
                    self.call(body, depth.checked_add(1)?)?;
                }
                Op::Flow(Flow::Define) => {
                    let function = self.pop()?;
                    self.functions.insert(function, code.body()?);
                }
                Op::Flow(Flow::Push { count, wide }) => self.stack.extend(code.pushed(count, wide)?),
                Op::Flow(Flow::If) => {
                    if self.pop()? == 0 {
                        code.skip(true)?;
                    }
                }
                Op::Flow(Flow::Else) => code.skip(false)?,
                Op::Flow(Flow::Jump) => code.jump(self.pop()?)?,
                Op::Flow(Flow::JumpIf { wanted }) => {
                    let (condition, offset) = (self.pop()?, self.pop()?);
                    if (condition != 0) == wanted {
                        code.jump(offset)?;
                    }
                }
                Op::Flow(Flow::EndIf) => {}
                Op::Flow(Flow::End) => return None,
                other @ (Op::Direct(_) | Op::Setting(_) | Op::Stack(_) | Op::Device(_) | Op::Put(_) | Op::Carry(_) | Op::Adjust(_)) => self.step(other)?,
            }
        }
        Some(())
    }
}

/// IUP の一つの点の行き先: 触った点 `a` と `b` の間の `knot` の座標。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: 元の座標が二つの触った点の間なら、em の単位の比を保つ所。外なら近い方の動いただけ動かした所 @test(the_untouched_points_keep_their_proportion)
fn between(knot: &Knot, a: &Knot, b: &Knot, axis: Axis) -> Option<i64> {
    let (low, high) = if a.units.along(axis) <= b.units.along(axis) { (a, b) } else { (b, a) };
    let first = knot.first.along(axis);
    let moved = |by: &Knot| first.checked_add(by.now.along(axis).checked_sub(by.first.along(axis))?);
    if first <= low.first.along(axis) {
        return moved(low);
    }
    if first >= high.first.along(axis) {
        return moved(high);
    }
    let distance = |to: i64, from: &Knot| to.checked_sub(from.units.along(axis));
    let (part, whole) = (distance(knot.units.along(axis), low)?, distance(high.units.along(axis), low)?);
    let span = high.now.along(axis).checked_sub(low.now.along(axis))?;
    low.now.along(axis).checked_add(scaled(part, span, whole)?)
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
