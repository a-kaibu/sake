//! TrueType の字形の命令: 白黒で描く大きさで、輪郭の点を画素の升目へ合わせる小さな機械。
//!
//! OpenType の仕様 (Microsoft Learn の TrueType instruction set) の命令のうち、msgothic.ttc の fpgm・prep・glyf が使うものだけを
//! 動かす。射影と自由のベクトルは縦か横の軸だけ、点の組は字形の点だけで、一度の命令は一つの点を動かす。他の命令や、範囲の外の
//! 番号、足りない積み重ねは `None` にして、呼ぶ側が描くのを断る。位置と制御値は 1/64 画素。
//!
//! 動かした点の画素は日本語の Windows の guest/widefont.ja-golden と比べる。

use super::ttf::OutlinePoint;
use super::cleartype::{Point as Placed, nearest, placed};
use crate::win::division::{ceil_div, floor_div};
use std::collections::BTreeMap;

/// 一つの字形で動かす命令の数の上限。
const MOST_STEPS: u32 = 1 << 20;
/// 関数の呼び出しの深さの上限。
const DEEPEST: u32 = 32;
/// 一画素。
const PIXEL: i64 = 64;

/// 縦か横の軸 (値は座標の組の添字)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Axis {
    X,
    Y,
}

/// 字形の点。
#[derive(Clone, Copy, Debug)]
struct Dot {
    /// em の単位の座標 (横, 縦)。
    units: (i64, i64),
    /// 拡大しただけの座標。
    scaled: (i64, i64),
    /// 命令で動かした座標。
    now: (i64, i64),
}

/// 座標の組の、軸 `axis` の値。
///
/// # 契約
/// - 後: X なら初めの、Y なら後の値
///
/// 篩型で絞らない: 座標はどの値でも (選ぶだけ)
#[flux_rs::spec(fn((i64, i64), Axis) -> i64)]
const fn along(pair: (i64, i64), axis: Axis) -> i64 {
    match axis {
        Axis::X => pair.0,
        Axis::Y => pair.1,
    }
}

/// フォントの命令の表。
#[derive(Clone, Copy, Debug)]
pub(super) struct Programs<'a> {
    /// 関数の定義 (fpgm)。
    pub(super) font: &'a [u8],
    /// 大きさごとの準備 (prep)。
    pub(super) prep: &'a [u8],
    /// 制御値 (cvt、em の単位)。
    pub(super) control: &'a [u8],
}

/// 命令を動かす機械。
struct Machine<'a> {
    /// 関数の番号ごとの、fpgm の中の本体の始まり。
    functions: BTreeMap<i64, usize>,
    font: &'a [u8],
    /// 制御値。
    control: Vec<i64>,
    /// em の画素の数。
    ppem: i64,
    dots: Vec<Dot>,
    /// 輪郭ごとの終わりの点の次の番号。
    ends: Vec<usize>,
    stack: Vec<i64>,
    axis: Axis,
    /// 参照点 0・1・2。
    refs: (usize, usize, usize),
    /// 残りの命令の数。
    left: u32,
    /// prep が字形の命令を止めたか (INSTCTRL の 1)。
    stopped: bool,
}

/// `at` の命令の次の位置 (押す命令は押すバイトも飛ばす)。
///
/// # 契約
/// - 拒む: 押す数のバイトが無ければ `None`
/// - 後: 命令とその後ろの数の列の次の位置 @test(the_pushes_are_skipped_whole)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize) -> Option<usize>)]
fn after(code: &[u8], at: usize) -> Option<usize> {
    let count = || code.get(at.checked_add(1)?).copied().map(usize::from);
    let length = match *code.get(at)? {
        0x40 => count()?.checked_add(2)?,
        0x41 => count()?.checked_mul(2)?.checked_add(2)?,
        op @ 0xB0..=0xB7 => usize::from(op).checked_sub(0xAE)?,
        op @ 0xB8..=0xBF => usize::from(op).checked_sub(0xB7)?.checked_mul(2)?.checked_add(1)?,
        _ => 1,
    };
    at.checked_add(length)
}

/// 成り立たない IF の後 (`or_else` なら ELSE の後でも止まる) か、ELSE から EIF の後の位置。
///
/// # 契約
/// - 拒む: 対になる EIF が無ければ `None`
/// - 後: 入れ子の IF を飛ばした、対になる ELSE か EIF の次の位置 @test(the_branches_nest)
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&[u8], usize, bool) -> Option<usize>)]
fn skipped(code: &[u8], mut at: usize, or_else: bool) -> Option<usize> {
    let mut depth = 0u32;
    loop {
        let op = *code.get(at)?;
        at = after(code, at)?;
        match op {
            0x58 => depth = depth.checked_add(1)?,
            0x1B if depth == 0 && or_else => return Some(at),
            0x59 if depth == 0 => return Some(at),
            0x59 => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
}

impl<'a> Machine<'a> {
    /// 積み重ねの上の値を取る。
    ///
    /// # 契約
    /// - 拒む: 空なら `None`
    /// - 後: 上の値を除いて返す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどの値でも (取るだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<i64>)]
    fn pop(&mut self) -> Option<i64> {
        self.stack.pop()
    }

    /// 積み重ねの上の値を番号として取る。
    ///
    /// # 契約
    /// - 拒む: 空か、負の値なら `None`
    /// - 後: 上の値を除いて返す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (使う側が範囲を見る)
    #[flux_rs::spec(fn(&mut Self) -> Option<usize>)]
    fn index(&mut self) -> Option<usize> {
        usize::try_from(self.pop()?).ok()
    }

    /// 積み重ねの上の二つの値を (下の値, 上の値) で取る。
    ///
    /// # 契約
    /// - 拒む: 二つ無ければ `None`
    /// - 後: 二つの値を除いて返す
    /// - 変える: self
    ///
    /// 篩型で絞らない: 値はどの値でも (取るだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<(i64, i64)>)]
    fn pair(&mut self) -> Option<(i64, i64)> {
        let over = self.pop()?;
        Some((self.pop()?, over))
    }

    /// 点 `at` の、今の軸の座標を `to` にする。
    ///
    /// # 契約
    /// - 拒む: 無い点なら `None`
    /// - 後: 今の軸の座標だけが `to`
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ断る)
    #[flux_rs::spec(fn(&mut Self, usize, i64) -> Option<()>)]
    fn put(&mut self, at: usize, to: i64) -> Option<()> {
        let dot = self.dots.get_mut(at)?;
        match self.axis {
            Axis::X => dot.now.0 = to,
            Axis::Y => dot.now.1 = to,
        }
        Some(())
    }

    /// 点 `at` の、今の軸の (em の単位, 拡大しただけ, 動かした) 座標。
    ///
    /// # 契約
    /// - 拒む: 無い点なら `None`
    /// - 後: 今の軸の三つの座標
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ断る)
    #[flux_rs::spec(fn(&Self, usize) -> Option<(i64, i64, i64)>)]
    fn see(&self, at: usize) -> Option<(i64, i64, i64)> {
        let dot = self.dots.get(at)?;
        Some((along(dot.units, self.axis), along(dot.scaled, self.axis), along(dot.now, self.axis)))
    }

    /// 点 `at` の今の軸の座標に `by` を足す。
    ///
    /// # 契約
    /// - 拒む: 無い点か溢れなら `None`
    /// - 後: 今の軸の座標だけが `by` 増えた
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ断る)
    #[flux_rs::spec(fn(&mut Self, usize, i64) -> Option<()>)]
    fn shift(&mut self, at: usize, by: i64) -> Option<()> {
        let (_, _, now) = self.see(at)?;
        self.put(at, now.checked_add(by)?)
    }

    /// MDRP[00000]: 点 `at` を、参照点 0 から元の輪郭と同じだけ離す。
    ///
    /// # 契約
    /// - 拒む: 無い点か溢れなら `None`
    /// - 後: 点は参照点 0 の今の座標から、em の単位の距離を拡大した分だけ離れ、参照点 1 は参照点 0、参照点 2 は `at` @test(the_relative_moves_keep_the_outline_distance)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ断る)
    #[flux_rs::spec(fn(&mut Self, usize, u16) -> Option<()>)]
    fn follow(&mut self, at: usize, upm: u16) -> Option<()> {
        let (from, _, base) = self.see(self.refs.0)?;
        let (units, _, _) = self.see(at)?;
        let apart = nearest(units.checked_sub(from)?.checked_mul(self.ppem)?.checked_mul(PIXEL)?, i64::from(upm));
        self.put(at, base.checked_add(apart)?)?;
        self.refs.1 = self.refs.0;
        self.refs.2 = at;
        Some(())
    }

    /// IP: 点 `at` を、参照点 1 と 2 の間の元の割合の位置に置く。
    ///
    /// # 契約
    /// - 拒む: 無い点、em の単位で重なる参照点、溢れなら `None`
    /// - 後: 参照点 1 の今の座標 + (元の離れ × 今の参照点の離れ / 元の参照点の離れ) を近い整数にした位置 @test(the_interpolation_keeps_the_ratio)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ断る)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<()>)]
    fn interpolate(&mut self, at: usize) -> Option<()> {
        let (first, _, first_now) = self.see(self.refs.1)?;
        let (second, _, second_now) = self.see(self.refs.2)?;
        let (units, _, _) = self.see(at)?;
        let whole = second.checked_sub(first).filter(|whole| *whole != 0)?;
        let part = units.checked_sub(first)?.checked_mul(second_now.checked_sub(first_now)?)?;
        self.put(at, first_now.checked_add(nearest(part, whole))?)
    }

    /// SHC[1]: 参照点 1 の動いた分だけ、輪郭 `contour` の参照点 1 の他の点を動かす。
    ///
    /// # 契約
    /// - 拒む: 無い輪郭か点か溢れなら `None`
    /// - 後: 輪郭の点の今の軸の座標が、参照点 1 の動いた分だけ増えた @test(a_contour_follows_its_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ断る)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<()>)]
    fn shift_contour(&mut self, contour: usize) -> Option<()> {
        let end = *self.ends.get(contour)?;
        let start = contour.checked_sub(1).map_or(Some(0), |before| self.ends.get(before).copied())?;
        let (_, scaled, now) = self.see(self.refs.1)?;
        let moved = now.checked_sub(scaled)?;
        for at in start..end {
            if at != self.refs.1 {
                self.shift(at, moved)?;
            }
        }
        Some(())
    }

    /// 関数 `number` を `times` 回呼ぶ。
    ///
    /// # 契約
    /// - 拒む: 定義の無い番号か、呼び出しが深すぎるか、[`Machine::run`] の拒むものなら `None`
    /// - 後: 本体を ENDF まで `times` 回動かした @test(the_calls_repeat_the_body)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号と回数はどの値でも (命令の数の上限で止まる)
    #[flux_rs::spec(fn(&mut Self, i64, i64, u32, u16) -> Option<()>)]
    fn call(&mut self, number: i64, times: i64, depth: u32, upm: u16) -> Option<()> {
        let body = *self.functions.get(&number)?;
        let depth = depth.checked_add(1).filter(|depth| *depth <= DEEPEST)?;
        for _ in 0..times {
            self.run(self.font, body, depth, upm)?;
        }
        Some(())
    }

    /// `code` の命令を `at` から、終わりか ENDF まで動かす。
    ///
    /// # 契約
    /// - 拒む: 知らない命令、足りない積み重ね、範囲の外の番号、溢れ、多すぎる命令なら `None`
    /// - 後: 命令の順に、OpenType の仕様の通りに機械を進めた @test(sake::guests widefont_matches_japanese_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
    #[flux_rs::spec(fn(&mut Self, &[u8], usize, u32, u16) -> Option<()>)]
    fn run(&mut self, code: &'a [u8], mut at: usize, depth: u32, upm: u16) -> Option<()> {
        while let Some(&op) = code.get(at) {
            self.left = self.left.checked_sub(1)?;
            let next = after(code, at)?;
            match op {
                0x40 | 0xB0..=0xB7 => {
                    let first = at.checked_add(if op == 0x40 { 2 } else { 1 })?;
                    self.stack.extend(code.get(first..next)?.iter().map(|byte| i64::from(*byte)));
                }
                0x41 | 0xB8..=0xBF => {
                    let first = at.checked_add(if op == 0x41 { 2 } else { 1 })?;
                    self.stack.extend(code.get(first..next)?.as_chunks::<2>().0.iter().map(|word| i64::from(i16::from_be_bytes(*word))));
                }
                0x2A => {
                    let (number, times) = (self.pop()?, self.pop()?);
                    self.call(number, times, depth, upm)?;
                }
                0x2B => {
                    let number = self.pop()?;
                    self.call(number, 1, depth, upm)?;
                }
                0x2C => {
                    let number = self.pop()?;
                    self.functions.insert(number, next);
                    at = next;
                    while *code.get(at)? != 0x2D {
                        at = after(code, at)?;
                    }
                    at = at.checked_add(1)?;
                    continue;
                }
                0x2D => return Some(()),
                0x58 => {
                    if self.pop()? == 0 {
                        at = skipped(code, next, true)?;
                        continue;
                    }
                }
                0x1B => {
                    at = skipped(code, next, false)?;
                    continue;
                }
                _ => self.step(op, upm)?,
            }
            at = next;
        }
        Some(())
    }

    /// 命令の並びを変えない命令 `op` を一つ動かす。
    ///
    /// # 契約
    /// - 拒む: 知らない命令、足りない積み重ね、範囲の外の番号、溢れなら `None`
    /// - 後: OpenType の仕様の通りに、軸・参照点・積み重ね・制御値・点を一つ進めた @test(the_relative_moves_keep_the_outline_distance) @test(the_unknown_programs_are_refused) @test(sake::guests widefont_matches_japanese_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 命令はどの値でも (知らなければ断る)
    #[flux_rs::spec(fn(&mut Self, u8, u16) -> Option<()>)]
    fn step(&mut self, op: u8, upm: u16) -> Option<()> {
        match op {
            0x00 => self.axis = Axis::Y,
            0x01 => self.axis = Axis::X,
            0x10 => self.refs.0 = self.index()?,
            0x11 => self.refs.1 = self.index()?,
            0x12 => self.refs.2 = self.index()?,
            // SZPS: 字形の点の組 (1) だけ。
            0x16 => {
                self.pop().filter(|zone| *zone == 1)?;
            }
            0x20 => self.stack.push(*self.stack.last()?),
            // POP と、SCANCTRL・SCANTYPE (値は sysface の ScanControl が prep から読む)。
            0x21 | 0x85 | 0x8D => {
                self.pop()?;
            }
            0x23 => {
                let (over, under) = (self.pop()?, self.pop()?);
                self.stack.extend([over, under]);
            }
            0x35 => {
                let contour = self.index()?;
                self.shift_contour(contour)?;
            }
            0x38 => {
                let (by, dot) = (self.pop()?, self.index()?);
                self.shift(dot, by)?;
            }
            0x39 => {
                let dot = self.index()?;
                self.interpolate(dot)?;
            }
            0x44 => {
                let (value, slot) = (self.pop()?, self.index()?);
                *self.control.get_mut(slot)? = value;
            }
            0x45 => {
                let slot = self.index()?;
                self.stack.push(*self.control.get(slot)?);
            }
            0x46 => {
                let dot = self.index()?;
                let (_, _, now) = self.see(dot)?;
                self.stack.push(now);
            }
            0x48 => {
                let (to, dot) = (self.pop()?, self.index()?);
                self.put(dot, to)?;
            }
            0x4B => self.stack.push(self.ppem),
            0x51 => {
                let (under, over) = self.pair()?;
                self.stack.push(i64::from(under <= over));
            }
            0x53 => {
                let (under, over) = self.pair()?;
                self.stack.push(i64::from(under >= over));
            }
            0x54 => {
                let (under, over) = self.pair()?;
                self.stack.push(i64::from(under == over));
            }
            0x55 => {
                let (under, over) = self.pair()?;
                self.stack.push(i64::from(under != over));
            }
            0x59 => {}
            0x60 => {
                let (under, over) = self.pair()?;
                self.stack.push(under.checked_add(over)?);
            }
            0x61 => {
                let (under, over) = self.pair()?;
                self.stack.push(under.checked_sub(over)?);
            }
            0x65 => {
                let value = self.pop()?;
                self.stack.push(value.checked_neg()?);
            }
            0x66 => {
                let value = self.pop()?;
                self.stack.push(floor_div(value, PIXEL).checked_mul(PIXEL)?);
            }
            0x67 => {
                let value = self.pop()?;
                self.stack.push(ceil_div(value, PIXEL).checked_mul(PIXEL)?);
            }
            0x8E => {
                let (selector, value) = (self.pop()?, self.pop()?);
                if selector != 1 {
                    return None;
                }
                self.stopped = value != 0;
            }
            0xC0 => {
                let dot = self.index()?;
                self.follow(dot, upm)?;
            }
            _ => return None,
        }
        Some(())
    }
}

/// em が `ppem` 画素の大きさの輪郭 `contours` を、字形の命令 `code` で画素の升目へ合わせる。
///
/// # 契約
/// - 前: `upm` は 0 でない
/// - 拒む: [`Machine::run`] の拒む命令なら `None`
/// - 後: fpgm・prep・字形の命令の順に動かした、輪郭ごとの 1/64 画素の点。prep が字形の命令を止めれば拡大しただけの点 @test(sake::guests widefont_matches_japanese_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (溢れは断る)
#[flux_rs::spec(fn(&Programs, &[u8], &[Vec<OutlinePoint>], u32, u16) -> Option<Vec<Vec<Placed>>>)]
pub(super) fn fitted(programs: &Programs<'_>, code: &[u8], contours: &[Vec<OutlinePoint>], ppem: u32, upm: u16) -> Option<Vec<Vec<Placed>>> {
    let scaled = |units: i16| placed(units, ppem, upm);
    let mut ends = Vec::with_capacity(contours.len());
    let mut dots = Vec::new();
    for contour in contours {
        dots.extend(contour.iter().map(|point| {
            let at = (scaled(point.x), scaled(point.y));
            Dot { units: (i64::from(point.x), i64::from(point.y)), scaled: at, now: at }
        }));
        ends.push(dots.len());
    }
    let control = programs.control.as_chunks::<2>().0.iter().map(|word| scaled(i16::from_be_bytes(*word))).collect();
    let mut machine = Machine { functions: BTreeMap::new(), font: programs.font, control, ppem: i64::from(ppem), dots, ends, stack: Vec::new(), axis: Axis::X, refs: (0, 0, 0), left: MOST_STEPS, stopped: false };
    machine.run(programs.font, 0, 0, upm)?;
    machine.run(programs.prep, 0, 0, upm)?;
    if !machine.stopped {
        machine.stack.clear();
        machine.axis = Axis::X;
        machine.run(code, 0, 0, upm)?;
    }
    let mut dots = machine.dots.iter();
    Some(contours.iter().map(|contour| contour.iter().zip(dots.by_ref()).map(|(point, dot)| Placed { x: dot.now.0, y: dot.now.1, on: point.on }).collect()).collect())
}

#[cfg(test)]
mod tests;
