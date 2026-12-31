//! ベクタ化されたハンドラ (AddVectoredExceptionHandler・AddVectoredContinueHandler) の二つの一覧。呼び方は sake の
//! `kernel32::seh::vectored`。順と答えの扱いは Windows 実機で測った (guest/vectored.golden)。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

/// ハンドラの一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum List {
    /// 例外のハンドラ (AddVectoredExceptionHandler)。
    Exceptions,
    /// 続ける時のハンドラ (AddVectoredContinueHandler)。
    Continues,
}

/// 一覧の中の置き所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    /// 先頭。
    First,
    /// 末尾。
    Last,
}

/// 登録の番号の初めの境: 末尾へ足す番号はここから上り、先頭へ足す番号はここから下る。
const MIDDLE: u32 = 0x4000_0000;

/// プロセスの二つの一覧。登録の番号 (ゲストへ返す値) の順が呼ぶ順で、番号は二つの一覧を通じて二度使わない。
/// 配送は呼んでいる番号だけを覚えて次をその番号より後から探すので、呼ばれている間に足しても外しても、
/// 残りの順は崩れない。
#[derive(Debug, Save)]
pub struct Vectored {
    exceptions: BTreeMap<u32, u32>,
    continues: BTreeMap<u32, u32>,
    numbers: Numbers,
}

/// 登録の番号の、使った範囲 (`lowest` 以上 `next` 未満)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Numbers {
    /// 先頭へ最後に足した番号。
    lowest: u32,
    /// 末尾へ次に足す番号。
    next: u32,
}

impl Numbers {
    /// `place` へ足す番号と、それを使った後の範囲。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: 番号は 0 でなく、使った範囲の外で、先頭ならその前、末尾ならその後ろ。新しい範囲は前の範囲と番号を含む @kani(vectored_numbers_are_fresh)
    const fn give(self, place: Place) -> Option<(u32, Numbers)> {
        match place {
            Place::First if self.lowest <= 1 => None,
            Place::First => {
                let number = self.lowest.saturating_sub(1);
                Some((number, Numbers { lowest: number, next: self.next }))
            }
            Place::Last if self.next == u32::MAX => None,
            Place::Last => Some((self.next, Numbers { lowest: self.lowest, next: self.next.saturating_add(1) })),
        }
    }
}

impl Default for Vectored {
    fn default() -> Vectored {
        Vectored::new()
    }
}

impl Vectored {
    /// 空の一覧。
    #[must_use]
    pub const fn new() -> Vectored {
        Vectored { exceptions: BTreeMap::new(), continues: BTreeMap::new(), numbers: Numbers { lowest: MIDDLE, next: MIDDLE } }
    }

    /// 一覧 `list` の `place` へ `handler` を足し、その番号を返す。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: `handler` が一覧の先頭か末尾にあり、答えは 0 でなく、今までに返したどの番号とも違う @test(numbers_are_never_reused_and_keep_the_order)
    #[flux_rs::spec(fn(&mut Self, List, Place, u32) -> Option<u32>)]
    pub fn add(&mut self, list: List, place: Place, handler: u32) -> Option<u32> {
        let (number, numbers) = self.numbers.give(place)?;
        self.numbers = numbers;
        self.list_mut(list).insert(number, handler);
        Some(number)
    }

    /// 一覧 `list` から番号 `number` の登録を外す。あったかを返す。
    ///
    /// # 契約
    /// - 後: `number` が一覧 `list` にあれば外して真。無ければ (他の一覧の番号も) 偽 @test(numbers_are_never_reused_and_keep_the_order)
    #[flux_rs::spec(fn(&mut Self, List, u32) -> bool)]
    pub fn remove(&mut self, list: List, number: u32) -> bool {
        self.list_mut(list).remove(&number).is_some()
    }

    /// 一覧 `list` の、`after` より後 (`None` なら先頭) の最初の登録の番号とハンドラ。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None`
    /// - 後: `after` より大きい一番小さい番号とそのハンドラ。`after` がもう一覧に無くてもよい @test(numbers_are_never_reused_and_keep_the_order)
    pub fn following(&self, list: List, after: Option<u32>) -> Option<(u32, u32)> {
        let entries = match list {
            List::Exceptions => &self.exceptions,
            List::Continues => &self.continues,
        };
        let from = after.map(core::ops::Bound::Excluded).absent(Absent::Omitted, core::ops::Bound::Unbounded);
        entries.range((from, core::ops::Bound::Unbounded)).next().map(|(number, handler)| (*number, *handler))
    }

    /// 一覧 `list` の表。
    #[flux_rs::spec(fn(&mut Self, List) -> &mut BTreeMap<u32, u32>)]
    const fn list_mut(&mut self, list: List) -> &mut BTreeMap<u32, u32> {
        match list {
            List::Exceptions => &mut self.exceptions,
            List::Continues => &mut self.continues,
        }
    }
}

/// ベクタ化されたハンドラの答えが EXCEPTION_CONTINUE_EXECUTION か。
///
/// # 契約
/// - 後: 0xFFFFFFFF だけ真 @kani(only_minus_one_continues)
#[must_use]
pub const fn continues(answer: u32) -> bool {
    answer == u32::MAX
}
