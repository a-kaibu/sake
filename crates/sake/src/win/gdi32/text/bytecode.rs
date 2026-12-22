//! TrueType のグリフの命令の実行: em の単位の輪郭を、横と縦の画素の大きさに合わせた 1/64 画素の輪郭にする。
//!
//! 命令は OpenType の仕様 (Microsoft Learn の TrueType の命令の一覧) に従う。持つのは msgothic.ttc の fpgm・prep・グリフの全ての命令が
//! 使うものだけで、他の命令は断る ([`Op::of`])。この命令は軸に沿ってしか点を動かさないので、向きは [`Axis`] だけで足りる。
//! 横と縦の大きさが違うとき (CreateFont の幅の指定)、CVT は大きい方の大きさで持ち、小さい方の軸では大きさの比を掛けて読む。
//! その積の半端は 0 から遠い方へ丸める (guest/glyphwidths.golden の、横がちょうど縦の半分の大きさ)。
//! 大きさを掛けた座標の半端は上へ丸める (guest/glyphbold.golden の、命令で動かない `<`・`>`・`。` の画素)。

mod op;

use self::op::Op;
use super::cleartype::{Dropout, Point, nearest};
use super::ttf::OutlinePoint;
use crate::win::division::floor_div;
use std::collections::BTreeMap;

/// 1 画素の座標の数 (26.6 の固定小数点)。
pub(super) const PIXEL: i64 = 64;
/// 大きさの比の 1 (16.16 の固定小数点)。
const ONE: i64 = 1 << 16;
/// 呼び出しの深さの上限。
const DEEPEST: usize = 16;
/// 一つの字で実行する命令の数の上限 (繰り返しの呼び出しが終わらない並びを断る)。
const LONGEST: u32 = 1 << 20;

/// em の画素の数 (横と縦)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ppem {
    /// 横。
    pub(super) wide: u32,
    /// 縦。
    pub(super) tall: u32,
}

impl Ppem {
    /// 横と縦が同じ大きさの、画素の数。
    ///
    /// # 契約
    /// - 拒む: 横と縦が違えば `None`
    /// - 後: 縦の数
    ///
    /// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(Self) -> Option<u32>)]
    pub(super) const fn square(self) -> Option<u32> {
        if self.wide == self.tall { Some(self.tall) } else { None }
    }
}

/// 射影と自由の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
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
    ///
    /// # 契約
    /// - 後: 横なら wide、縦なら tall
    const fn along(self, axis: Axis) -> T {
        match axis {
            Axis::X => self.wide,
            Axis::Y => self.tall,
        }
    }

    /// 向きの値の場所。
    ///
    /// # 契約
    /// - 後: 横なら wide、縦なら tall の場所
    /// - 変える: self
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
///
/// 篩型で絞らない: 値はどの値でも (溢れは断る)
#[flux_rs::spec(fn(i64, i64, i64) -> Option<i64>)]
fn scaled(value: i64, by: i64, over: i64) -> Option<i64> {
    let doubled = value.checked_mul(by)?.checked_mul(2)?.checked_add(over)?;
    (over > 0).then(|| floor_div(doubled, over.saturating_mul(2)))
}

/// 字の点。
#[derive(Clone, Copy, Debug)]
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
pub(super) struct Program<'a> {
    /// fpgm: 関数の定義。
    pub(super) functions: &'a [u8],
    /// prep: 大きさごとの準備。
    pub(super) prepare: &'a [u8],
    /// cvt の FWORD の並び。
    pub(super) controls: &'a [u8],
}

/// 一つの大きさの命令の実行の状態。
pub(super) struct Machine<'a> {
    /// em の画素の数。
    ppem: Pair<i64>,
    /// 大きい方の em の画素の数に対する比 (16.16)。
    ratio: Pair<i64>,
    /// em の単位。
    upm: i64,
    /// 関数。
    functions: BTreeMap<i64, &'a [u8]>,
    /// CVT (大きい方の大きさの 1/64 画素)。
    controls: Vec<i64>,
    /// 積んだ値。
    stack: Vec<i64>,
    /// 射影と自由の向き。
    axis: Axis,
    /// 基準の点。
    references: [usize; 3],
    /// 細い所を補う大きさの条件 (SCANCTRL)。
    scan_control: i64,
    /// 補い方 (SCANTYPE)。
    scan_type: i64,
    /// グリフの命令を実行しないか (INSTCTRL の選択 1)。
    silent: bool,
    /// 点 (輪郭の点、続いて送り幅の始まりと終わりの点) と、輪郭ごとの終わりの次の点の番号。
    knots: Vec<Knot>,
    ends: Vec<usize>,
    /// 残りの命令の数。
    left: u32,
}

/// 命令の列の読み手。
struct Code<'a> {
    /// 残り。
    rest: &'a [u8],
}

impl<'a> Code<'a> {
    /// 次のバイト。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None`
    /// - 後: 残りの頭のバイト
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<u8>)]
    const fn byte(&mut self) -> Option<u8> {
        let Some((first, rest)) = self.rest.split_first() else { return None };
        self.rest = rest;
        Some(*first)
    }

    /// [`Op::Push`] の値。
    ///
    /// # 契約
    /// - 拒む: 列が足りなければ `None`
    /// - 後: バイトは符号無し、語は符号付きのビッグエンディアンの値を並びの順に @test(the_pushed_words_are_signed)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの長さでも (読むだけ)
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, Op) -> Option<()>)]
    fn pass(&mut self, op: Op) -> Option<()> {
        if let Op::Push { count, wide } = op {
            self.pushed(count, wide)?;
        }
        Some(())
    }

    /// 関数の本体: ENDF の前まで。
    ///
    /// # 契約
    /// - 拒む: ENDF が無いか、知らない命令があれば `None`
    /// - 後: 今の位置から、対の ENDF の前まで。位置は ENDF の次 @test(the_functions_end_at_their_own_mark)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<&[u8]>)]
    fn body(&mut self) -> Option<&'a [u8]> {
        let whole = self.rest;
        loop {
            let before = self.rest.len();
            let op = Op::of(self.byte()?)?;
            if op == Op::End {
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
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, bool) -> Option<()>)]
    fn skip(&mut self, to_else: bool) -> Option<()> {
        let mut depth = 0u32;
        loop {
            let op = Op::of(self.byte()?)?;
            if op == Op::If {
                depth = depth.checked_add(1)?;
            } else if op == Op::Else && depth == 0 && to_else {
                return Some(());
            } else if op == Op::EndIf {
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
    /// - 拒む: 大きさか em の単位が 0 か、知らない命令か、値の足りない命令か、溢れがあれば `None`
    /// - 後: prep の終わりの CVT と描き方の決まり。向きと基準の点は始まりの値 @test(the_programs_of_the_gothic_run_at_every_size)
    ///
    /// 篩型で絞らない: 表はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(Program, u16, Ppem) -> Option<Self>)]
    pub(super) fn prepared(program: Program<'a>, upm: u16, size: Ppem) -> Option<Machine<'a>> {
        let ppem = Pair { wide: i64::from(size.wide), tall: i64::from(size.tall) };
        let (largest, upm) = (ppem.wide.max(ppem.tall), i64::from(upm));
        let ratio = Pair { wide: scaled(ppem.wide, ONE, largest)?, tall: scaled(ppem.tall, ONE, largest)? };
        let units = program.controls.as_chunks::<2>().0.iter().map(|word| i64::from(i16::from_be_bytes(*word)));
        let controls = units.map(|units| scaled(units, largest.checked_mul(PIXEL)?, upm)).collect::<Option<Vec<i64>>>()?;
        let mut machine = Machine {
            ppem,
            ratio,
            upm,
            functions: BTreeMap::new(),
            controls,
            stack: Vec::new(),
            axis: Axis::X,
            references: [0; 3],
            scan_control: 0,
            scan_type: 0,
            silent: false,
            knots: Vec::new(),
            ends: Vec::new(),
            left: LONGEST,
        };
        machine.run(program.functions, 0)?;
        machine.start();
        machine.run(program.prepare, 0)?;
        Some(machine)
    }

    /// 一つの命令の列の始まりの状態にする。
    ///
    /// # 契約
    /// - 後: 積んだ値は空、向きは横、基準の点は 0、命令の数は上限
    /// - 変える: self
    ///
    /// 篩型で絞らない: 決まった値を書くだけ
    #[flux_rs::spec(fn(&mut Self))]
    fn start(&mut self) {
        self.stack.clear();
        self.axis = Axis::X;
        self.references = [0; 3];
        self.left = LONGEST;
    }

    /// 細い所の標本の補い方。
    ///
    /// # 契約
    /// - 拒む: 大きさの他の条件 (SCANCTRL のビット 9 から 13) か、0 と 1 の他の SCANTYPE なら `None`
    /// - 後: SCANCTRL の条件に合えば SCANTYPE の補い方、合わなければ [`Dropout::Off`] @test(the_scan_control_follows_the_size)
    ///
    /// 篩型で絞らない: 決まりはどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self) -> Option<Dropout>)]
    pub(super) const fn dropout(&self) -> Option<Dropout> {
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
            _ => None,
        }
    }

    /// 輪郭 `contours` と送り幅の両端 `sides` (em の単位の横の座標) に大きさを掛け、グリフの命令 `code` を実行した輪郭。
    ///
    /// 送り幅の両端は、輪郭の点の次の二つの点 (OpenType の仕様の phantom points) として命令が動かせる。命令を実行する前に画素の境に丸める。
    ///
    /// # 契約
    /// - 拒む: 知らない命令か、値の足りない命令か、無い点・輪郭・CVT・関数の番号か、溢れがあれば `None`
    /// - 後: 輪郭ごとの今の座標。グリフの命令を実行しない大きさでは大きさを掛けただけの座標 @test(the_hinted_outline_is_that_of_freetype)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 輪郭はどの形でも (溢れは断る)
    #[flux_rs::spec(fn(&mut Self, &[Vec<OutlinePoint>], [i64; 2], &[u8]) -> Option<Vec<Vec<Point>>>)]
    pub(super) fn fit(&mut self, contours: &[Vec<OutlinePoint>], sides: [i64; 2], code: &'a [u8]) -> Option<Vec<Vec<Point>>> {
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
            let now = scaled(first, 1, PIXEL)?.checked_mul(PIXEL)?;
            let along = |wide: i64| Pair { wide, tall: 0 };
            self.knots.push(Knot { units: along(units), first: along(first), now: along(now), touched: Pair::default(), on: true });
        }
        if !self.silent {
            let controls = self.controls.clone();
            self.start();
            let ran = self.run(code, 0);
            self.controls = controls;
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

    /// 最後に [`Machine::fit`] したグリフの送り幅の画素の数。
    ///
    /// # 契約
    /// - 拒む: まだ [`Machine::fit`] していないか、溢れれば `None`
    /// - 後: 送り幅の両端の今の間隔に最も近い画素の数 @test(the_advance_ends_move_with_the_instructions)
    ///
    /// 篩型で絞らない: 引数が無い (点を引くだけ)
    #[flux_rs::spec(fn(&Self) -> Option<i32>)]
    pub(super) fn advance(&self) -> Option<i32> {
        let [.., start, end] = self.knots.as_slice() else { return None };
        i32::try_from(scaled(end.now.wide.checked_sub(start.now.wide)?, 1, PIXEL)?).ok()
    }

    /// 命令の列を終わりまで実行する。
    ///
    /// # 契約
    /// - 拒む: 知らない命令か、値の足りない命令か、無い番号か、溢れか、[`DEEPEST`]・[`LONGEST`] を超える実行なら `None`
    /// - 後: 列の全ての命令の働き @test(the_hinted_outline_is_that_of_freetype)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 列はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8], usize) -> Option<()>)]
    fn run(&mut self, code: &'a [u8], depth: usize) -> Option<()> {
        if depth > DEEPEST {
            return None;
        }
        let mut code = Code { rest: code };
        while let Some(byte) = code.byte() {
            self.left = self.left.checked_sub(1)?;
            match Op::of(byte)? {
                Op::Vectors(axis) => self.axis = axis,
                Op::Reference(which) => *self.references.get_mut(which)? = self.index()?,
                // 区域 0 (影の点) は使わない。
                Op::Zones => (self.pop()? == 1).then_some(())?,
                Op::Copy => {
                    let top = *self.stack.last()?;
                    self.stack.push(top);
                }
                Op::Drop => {
                    self.pop()?;
                }
                Op::Swap => {
                    let (b, a) = (self.pop()?, self.pop()?);
                    self.stack.extend([b, a]);
                }
                Op::Repeat => {
                    let (function, times) = (self.pop()?, self.pop()?);
                    let body = *self.functions.get(&function)?;
                    for _ in 0..times {
                        self.left = self.left.checked_sub(1)?;
                        self.run(body, depth.checked_add(1)?)?;
                    }
                }
                Op::Call => {
                    let function = self.pop()?;
                    let body = *self.functions.get(&function)?;
                    self.run(body, depth.checked_add(1)?)?;
                }
                Op::Define => {
                    let function = self.pop()?;
                    self.functions.insert(function, code.body()?);
                }
                Op::Push { count, wide } => self.stack.extend(code.pushed(count, wide)?),
                Op::Binary(binary) => {
                    let (b, a) = (self.pop()?, self.pop()?);
                    self.stack.push(binary.of(a, b)?);
                }
                Op::Unary(unary) => {
                    let a = self.pop()?;
                    self.stack.push(unary.of(a)?);
                }
                Op::If => {
                    if self.pop()? == 0 {
                        code.skip(true)?;
                    }
                }
                Op::Else => code.skip(false)?,
                Op::EndIf => {}
                Op::PixelsPerEm => self.stack.push(self.ppem.along(self.axis)),
                Op::ScanControl => self.scan_control = self.pop()?,
                Op::ScanType => self.scan_type = self.pop()?,
                Op::InstructionControl => {
                    let (selector, value) = (self.pop()?, self.pop()?);
                    (selector == 1).then_some(())?;
                    self.silent = value != 0;
                }
                Op::ReadControl => {
                    let index = self.index()?;
                    let value = nearest(self.controls.get(index)?.checked_mul(self.ratio.along(self.axis))?, ONE);
                    self.stack.push(value);
                }
                Op::WriteControl => {
                    let (value, index) = (self.pop()?, self.index()?);
                    *self.controls.get_mut(index)? = scaled(value, ONE, self.ratio.along(self.axis))?;
                }
                Op::Coordinate => {
                    let point = self.index()?;
                    let now = self.knots.get(point)?.now.along(self.axis);
                    self.stack.push(now);
                }
                Op::SetCoordinate => {
                    let (value, point) = (self.pop()?, self.index()?);
                    self.place(point, value)?;
                }
                Op::ShiftPixels => {
                    let (by, point) = (self.pop()?, self.index()?);
                    let now = self.knots.get(point)?.now.along(self.axis);
                    self.place(point, now.checked_add(by)?)?;
                }
                Op::ShiftContour => self.shift_contour()?,
                Op::MoveDirect => self.move_direct()?,
                Op::Interpolate => self.interpolate()?,
                Op::Untouched(axis) => self.fill(axis)?,
                Op::End => return None,
            }
        }
        Some(())
    }

    /// 積んだ値を一つ下ろす。
    ///
    /// # 契約
    /// - 拒む: 積んだ値が無ければ `None`
    /// - 後: 最後に積んだ値
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどの値でも (下ろすだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<i64>)]
    fn pop(&mut self) -> Option<i64> {
        self.stack.pop()
    }

    /// 積んだ番号を一つ下ろす。
    ///
    /// # 契約
    /// - 拒む: 積んだ値が無いか負なら `None`
    /// - 後: 番号
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (下ろすだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<usize>)]
    fn index(&mut self) -> Option<usize> {
        usize::try_from(self.pop()?).ok()
    }

    /// 点 `point` の今の向きの座標を `to` にし、触った印を付ける。
    ///
    /// # 契約
    /// - 拒む: 無い点なら `None`
    /// - 後: 今の向きの座標が `to`
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, usize, i64) -> Option<()>)]
    fn place(&mut self, point: usize, to: i64) -> Option<()> {
        let axis = self.axis;
        let knot = self.knots.get_mut(point)?;
        *knot.now.along_mut(axis) = to;
        *knot.touched.along_mut(axis) = true;
        Some(())
    }

    /// em の単位の長さ `units` に今の向きの大きさを掛けた長さ。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 最も近い 1/64 画素 (半分は上へ)
    ///
    /// 篩型で絞らない: 長さはどの値でも (溢れは断る)
    #[flux_rs::spec(fn(&Self, i64) -> Option<i64>)]
    fn length(&self, units: i64) -> Option<i64> {
        scaled(units, self.ppem.along(self.axis).checked_mul(PIXEL)?, self.upm)
    }

    /// SHC[1]: 下ろした番号の輪郭の、基準の点 1 の他の点を、基準の点 1 が動いただけ動かす。
    ///
    /// # 契約
    /// - 拒む: 無い輪郭か点か、溢れなら `None`
    /// - 後: 輪郭の点の今の向きの座標に、基準の点 1 の今と元の差を足した
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    fn shift_contour(&mut self) -> Option<()> {
        let contour = self.index()?;
        let [_, base, _] = self.references;
        let knot = self.knots.get(base)?;
        let moved = knot.now.along(self.axis).checked_sub(knot.first.along(self.axis))?;
        let end = *self.ends.get(contour)?;
        let from = match contour.checked_sub(1) {
            Some(before) => *self.ends.get(before)?,
            None => 0,
        };
        for point in (from..end).filter(|point| *point != base) {
            let now = self.knots.get(point)?.now.along(self.axis);
            self.place(point, now.checked_add(moved)?)?;
        }
        Some(())
    }

    /// MDRP[00000]: 下ろした点を、基準の点 0 の今の位置から、em の単位の距離に大きさを掛けた所へ動かす。
    ///
    /// # 契約
    /// - 拒む: 無い点か、溢れなら `None`
    /// - 後: 点を動かし、基準の点 1 を基準の点 0 に、基準の点 2 をこの点にした
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    fn move_direct(&mut self) -> Option<()> {
        let point = self.index()?;
        let [base, ..] = self.references;
        let origin = self.knots.get(base)?;
        let units = self.knots.get(point)?.units.along(self.axis).checked_sub(origin.units.along(self.axis))?;
        let to = origin.now.along(self.axis).checked_add(self.length(units)?)?;
        self.place(point, to)?;
        self.references = [base, base, point];
        Some(())
    }

    /// IP: 下ろした点を、基準の点 1 と 2 の元の間隔の比を保つ所へ動かす。
    ///
    /// # 契約
    /// - 拒む: 無い点か、溢れなら `None`
    /// - 後: 基準の点 1 からの元の距離に、二つの基準の点の間隔の今と元の比を掛けた所。元の間隔が 0 なら元の距離だけ離れた所
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<()>)]
    fn interpolate(&mut self) -> Option<()> {
        let point = self.index()?;
        let [_, one, two] = self.references;
        let (one, two, knot) = (self.knots.get(one)?, self.knots.get(two)?, self.knots.get(point)?);
        let at = |knot: &Knot| (knot.units.along(self.axis), knot.now.along(self.axis));
        let ((units, now), (units_two, now_two), (units_point, _)) = (at(one), at(two), at(knot));
        let distance = units_point.checked_sub(units)?;
        let whole = units_two.checked_sub(units)?;
        let apart = match whole {
            0 => self.length(distance)?,
            _ => nearest(distance.checked_mul(now_two.checked_sub(now)?)?, whole),
        };
        self.place(point, now.checked_add(apart)?)
    }

    /// IUP: 輪郭ごとに、触っていない点を、輪郭の上で前後の触った点の間に補間する。
    ///
    /// # 契約
    /// - 拒む: 溢れれば `None`
    /// - 後: 触った点の無い輪郭はそのまま。触っていない点は、元の座標が前後の触った点の間なら比を保つ所へ、外なら近い方と同じだけ動かした @test(the_untouched_points_keep_their_proportion)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 輪郭はどの形でも (表を引くだけ)
    #[flux_rs::spec(fn(&mut Self, Axis) -> Option<()>)]
    fn fill(&mut self, axis: Axis) -> Option<()> {
        let mut from = 0;
        for end in self.ends.clone() {
            let contour = self.knots.get_mut(from..end)?;
            from = end;
            let mut touched = Vec::new();
            for (at, knot) in contour.iter().enumerate() {
                if knot.touched.along(axis) {
                    touched.push(at);
                }
            }
            for (order, &before) in touched.iter().enumerate() {
                let after = *touched.get(order.checked_add(1)?).or(touched.first())?;
                let ends = (*contour.get(before)?, *contour.get(after)?);
                let mut at = before;
                loop {
                    at = at.checked_add(1).filter(|next| *next < contour.len()).unwrap_or(0);
                    if at == after {
                        break;
                    }
                    let knot = contour.get_mut(at)?;
                    *knot.now.along_mut(axis) = between(knot, &ends.0, &ends.1, axis)?;
                }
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
///
/// 篩型で絞らない: 座標はどの値でも (溢れは断る)
#[flux_rs::spec(fn(&Knot, &Knot, &Knot, Axis) -> Option<i64>)]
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
