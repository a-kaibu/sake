//! 命令の列の読み方: 飛び越し、数の並び、関数の中身。

use super::*;

/// 命令の列の読み手。
pub(super) struct Code<'a> {
    /// 列の全体。
    whole: &'a [u8],
    /// 残り。
    rest: &'a [u8],
    /// 命令の集まり。
    set: Set,
}

impl<'a> Code<'a> {
    /// 列 `whole` の始まり。
    pub(super) const fn new(whole: &'a [u8], set: Set) -> Code<'a> {
        Code { whole, rest: whole, set }
    }

    /// 直前に読んだ 1 バイトの命令の位置から `offset` バイト先へ移る (JMPR・JROT・JROF)。
    ///
    /// # 契約
    /// - 拒む: 列の外へ移るなら `None`
    /// - 後: 移った位置から読む @test(the_jumps_count_from_their_own_place)
    pub(super) fn jump(&mut self, offset: i64) -> Option<()> {
        let at = self.whole.len().checked_sub(self.rest.len())?.checked_sub(1)?;
        let to = usize::try_from(i64::try_from(at).ok()?.checked_add(offset)?).ok()?;
        self.rest = self.whole.get(to..)?;
        Some(())
    }

    /// 次のバイト。
    #[flux_rs::spec(fn(&mut Self) -> Option<u8>)]
    pub(super) const fn byte(&mut self) -> Option<u8> {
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
    pub(super) fn pushed(&mut self, count: Option<u8>, wide: bool) -> Option<Vec<i64>> {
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
        pub(super) fn body(&mut self) -> Option<&'a [u8]> {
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
    pub(super) fn skip(&mut self, to_else: bool) -> Option<()> {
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

/// IUP の一つの点の行き先: 触った点 `a` と `b` の間の `knot` の座標。
///
/// # 契約
/// - 拒む: 溢れれば `None`
/// - 後: 元の座標が二つの触った点の間なら、em の単位の比を保つ所。外なら近い方の動いただけ動かした所 @test(the_untouched_points_keep_their_proportion)
pub(super) fn between(knot: &Knot, a: &Knot, b: &Knot, axis: Axis) -> Option<i64> {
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
