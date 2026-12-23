//! 絵の見せる時刻: 組に書かれた時刻を、その組で始まる最初の絵へ結びつける (ISO/IEC 11172-1 の 2.4.4.3 節)。

use std::collections::VecDeque;

use crate::system::{Payload, Ticks};
use crate::video::{Rate, Start, next_start};

/// 溜めている要素ストリームの中の位置に書かれた、まだ絵に結びつけていない時刻。
#[derive(Clone, Debug, Default)]
pub(super) struct Marks {
    /// 位置 (溜めている要素ストリームの初めから) と時刻。位置の順。
    left: VecDeque<(usize, Ticks)>,
}

impl Marks {
    /// 位置 `at` から始まる組の時刻 `start` を覚える。
    ///
    /// # 契約
    /// - 後: 時刻のある組だけを、位置の順の最後に足す @test(a_time_belongs_to_the_first_picture_of_its_packet)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, usize, Option<Ticks>))]
    pub(super) fn put(&mut self, at: usize, start: Option<Ticks>) {
        self.left.extend(start.map(|start| (at, start)));
    }

    /// 位置 `at` から始まる絵の時刻。
    ///
    /// # 契約
    /// - 拒む: `at` までに始まる組に、まだ使っていない時刻が無ければ `None`
    /// - 後: `at` までに始まる組の時刻のうち最後のもの。`at` までの時刻は残らない @test(a_time_belongs_to_the_first_picture_of_its_packet)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&mut Self, usize) -> Option<Ticks>)]
    pub(super) fn take(&mut self, at: usize) -> Option<Ticks> {
        let mut last = None;
        while let Some((_, start)) = self.left.pop_front_if(|(from, _)| *from <= at) {
            last = Some(start);
        }
        last
    }

    /// 溜めている要素ストリームの、初めの `count` バイトを捨てた。
    ///
    /// # 契約
    /// - 後: 位置は残りの初めから数える。捨てた所で始まる組の時刻は、残りの初めにある @test(a_time_belongs_to_the_first_picture_of_its_packet)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 個数はどの値でも (引くだけ)
    #[flux_rs::spec(fn(&mut Self, usize))]
    pub(super) fn forget(&mut self, count: usize) {
        for (at, _) in &mut self.left {
            *at = at.saturating_sub(count);
        }
    }
}

/// 見せた絵の時刻: 書かれた時刻と、その後の時刻の無い絵の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Shown {
    from: Ticks,
    since: u64,
}

/// 組 `payloads` の中の絵のうち、最後に見せる絵の時刻。絵の速さは `rate`。
///
/// 組に時刻の無い絵は、一つ前に見せる絵の一枚分の後に見せる。
///
/// # 契約
/// - 拒む: 時刻の書かれた絵が一つも無ければ `None`
/// - 後: 見せる順の最後の絵の時刻。始めが見えない絵は数えない @test(the_last_picture_is_the_last_shown)
///
/// 篩型で絞らない: 組はどの長さでも (読むだけ)
#[must_use]
#[flux_rs::spec(fn(&[Payload], Rate) -> Option<Ticks>)]
pub fn last_shown(payloads: &[Payload], rate: Rate) -> Option<Ticks> {
    let mut marks = Marks::default();
    let mut data = Vec::new();
    for payload in payloads {
        marks.put(data.len(), payload.start);
        data.extend_from_slice(&payload.data);
    }
    let mut shown: Option<Shown> = None;
    let mut show = |start: Option<Ticks>| {
        shown = match (start, shown) {
            (Some(from), _) => Some(Shown { from, since: 0 }),
            (None, Some(last)) => Some(Shown { since: last.since.saturating_add(1), ..last }),
            (None, None) => None,
        };
    };
    // まだ見せていない参照の絵。
    let mut waiting: Option<Option<Ticks>> = None;
    let mut at = 0;
    while let Some((start, after)) = next_start(&data, at) {
        at = after;
        if start != Start::Picture {
            continue;
        }
        let time = marks.take(after.saturating_sub(4));
        // 絵の種類は、開始符号の後の 10 ビットの番号の次の 3 ビット。
        if data.get(after.saturating_add(1)).is_some_and(|byte| byte >> 3 & 7 == 3) {
            show(time);
        } else if let Some(before) = waiting.replace(time) {
            show(before);
        }
    }
    if let Some(last) = waiting {
        show(last);
    }
    let Shown { from, since } = shown?;
    let after = since.checked_mul(90_000)?.checked_mul(u64::from(rate.seconds))?.checked_div(u64::from(rate.frames))?;
    from.after(after)
}

#[cfg(test)]
mod tests;
