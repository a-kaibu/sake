//! FLS の番号と、スレッドとファイバーごとの値 (`FlsAlloc`・`FlsSetValue`・`FlsGetValue`・`FlsFree`)。後始末の関数は呼ばず、呼ぶものを
//! 順に返す。Windows 実機との照合は sake の guest/fls.c・guest/flsorder.c・guest/flsexit.c の縦断試験。

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeMap;
use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 番号の上限 (この値は含まない)。
const LIMIT: u32 = 4080;

/// 確保した形の番号 (1 から 4079)。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent, valid = |index: &Index| (1..LIMIT).contains(&index.0))]
pub struct Index(u32);

/// ゲストの渡した番号。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Named {
    /// 範囲の中の番号 (確保してあるとは限らない)。
    Slot(Index),
    /// 0 (測っていない)。
    Zero,
    /// 範囲の外。
    Outside,
}

impl Index {
    /// 番号 `raw` の読み方。
    ///
    /// # 契約
    /// - 後: 0 は [`Named::Zero`]、1 から 4079 は [`Named::Slot`]、他は [`Named::Outside`] @kani(fls_index_rules) @test(numbers_are_named_by_range)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub const fn named(raw: u32) -> Named {
        match raw {
            0 => Named::Zero,
            1..LIMIT => Named::Slot(Index(raw)),
            _ => Named::Outside,
        }
    }

    /// 番号の値。
    ///
    /// # 契約
    /// - 後: ゲストに返す数 @test(numbers_are_named_by_range)
    #[must_use]
    pub const fn get(self) -> u32 {
        self.0
    }

    /// 使っている最も大きい番号 `top` (無ければ 0) の次の番号。
    ///
    /// # 契約
    /// - 拒む: 次が範囲の外なら `None`
    /// - 後: `top + 1` @kani(fls_index_rules) @test(a_full_top_tells_why)
    ///
    /// 篩型で絞らない: 番号はどの値でも (一つ足すだけ)
    const fn next(top: u32) -> Option<Index> {
        match top.checked_add(1) {
            Some(next) if next < LIMIT => Some(Index(next)),
            _ => None,
        }
    }
}

/// 番号を確保できない理由。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exhausted {
    /// 全ての番号を使っている。
    Full,
    /// 最後の番号まで使った後で、下に空きがある (どれを返すかは測っていない)。
    ReuseAfterTop,
}

/// 呼ぶ後始末の関数と、渡す値。
pub type Cleanup = (u32, u64);

/// 一つのスレッドかファイバーの欄。
#[derive(Debug, Save)]
struct Slots {
    /// 欄を作った順 (FlsFree の後始末の順)。
    #[save(1)]
    born: u64,
    /// 0 でない値。
    #[save(2)]
    values: BTreeMap<Index, u64>,
}

/// 番号と、スレッドごとの値。
#[derive(Debug, Save)]
pub struct Fls<T: Ord> {
    /// 使っている番号と後始末の関数 (0 は無し)。
    #[save(1)]
    used: BTreeMap<Index, u32>,
    /// 欄のあるスレッドと、その欄 (ファイバーなら今のファイバーのもの)。
    #[save(2)]
    values: BTreeMap<T, Slots>,
    /// 眠っているファイバー (記録の番地) の欄。
    #[save(3)]
    asleep: BTreeMap<u32, Slots>,
    /// 次に作る欄の順。
    #[save(4)]
    next: u64,
}

/// ファイバーの切り替え。番号は記録の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Turn {
    /// 離れるファイバー。
    pub from: u32,
    /// 移る先のファイバー。
    pub to: u32,
}

impl<T: Ord> Default for Fls<T> {
    fn default() -> Fls<T> {
        Fls { used: BTreeMap::new(), values: BTreeMap::new(), asleep: BTreeMap::new(), next: 0 }
    }
}

impl<T: Ord + Copy> Fls<T> {
    /// 後始末の関数 `function` (0 は無し) の番号を確保する。
    ///
    /// # 契約
    /// - 拒む: 最も大きい番号まで使っていれば [`Exhausted`] で何も変えない
    /// - 後: 使っている最も大きい番号の次 @test(calls_match_the_plain_table) @test(a_full_top_tells_why)
    ///
    /// 篩型で絞らない: 関数の番地はゲストが決める
    pub fn alloc(&mut self, function: u32) -> Result<Index, Exhausted> {
        let top = self.used.keys().next_back().map(|index| index.0).absent(Absent::Empty, 0);
        let Some(next) = Index::next(top) else {
            let hole = (1..LIMIT).any(|raw| !self.used.contains_key(&Index(raw)));
            return Err(if hole { Exhausted::ReuseAfterTop } else { Exhausted::Full });
        };
        self.used.insert(next, function);
        Ok(next)
    }

    /// `thread` の番号 `index` の値。
    ///
    /// # 契約
    /// - 拒む: 欄の無いスレッドは `None`
    /// - 後: 置いた値。置いていなければ 0 @test(calls_match_the_plain_table)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[must_use]
    pub fn get(&self, thread: T, index: Index) -> Option<u64> {
        self.values.get(&thread).map(|slots| slots.values.get(&index).copied().absent(Absent::Unset, 0))
    }

    /// `thread` の番号 `index` に値を置く。欄が無ければ作る。
    ///
    /// # 契約
    /// - 後: [`Fls::get`] が `value` を答える。0 は覚えない @test(calls_match_the_plain_table)
    ///
    /// 篩型で絞らない: 値はゲストが決める
    pub fn set(&mut self, thread: T, index: Index, value: u64) {
        let slots = self.values.entry(thread).or_insert_with(|| {
            let born = self.next;
            self.next = born.saturating_add(1);
            Slots { born, values: BTreeMap::new() }
        });
        if value == 0 {
            slots.values.remove(&index);
        } else {
            slots.values.insert(index, value);
        }
    }

    /// 番号 `index` を空け、全ての欄の値を取り除いて、呼ぶ後始末を返す。
    ///
    /// # 契約
    /// - 拒む: 確保していない番号は `None` で何も変えない
    /// - 後: 関数があれば、0 でない値を欄を作った順に @test(calls_match_the_plain_table)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub fn free(&mut self, index: Index) -> Option<Vec<Cleanup>> {
        let function = self.used.remove(&index)?;
        let mut taken: Vec<(u64, u64)> = Vec::new();
        for slots in self.values.values_mut().chain(self.asleep.values_mut()) {
            if let Some(value) = slots.values.remove(&index) {
                taken.push((slots.born, value));
            }
        }
        if function == 0 {
            return Some(Vec::new());
        }
        taken.sort_unstable();
        Some(taken.into_iter().map(|(_, value)| (function, value)).collect())
    }

    /// `thread` の欄を、後始末を呼ばずに捨てる。
    ///
    /// # 契約
    /// - 後: 欄が無くなる @test(calls_match_the_plain_table)
    pub fn forget(&mut self, thread: T) {
        self.values.remove(&thread);
    }

    /// 終わる `thread` の欄を捨て、呼ぶ後始末を番号の順に返す。
    ///
    /// # 契約
    /// - 後: 欄が無くなり、関数のある番号の値を番号の順に @test(calls_match_the_plain_table)
    #[must_use = "返した後始末は呼ぶ"]
    pub fn thread_ends(&mut self, thread: T) -> Vec<Cleanup> {
        self.values.remove(&thread).map(|slots| self.cleanups_of(&slots)).absent(Absent::Unset, Vec::new())
    }

    /// 消える眠ったファイバー `record` の欄を捨て、呼ぶ後始末を番号の順に返す。
    ///
    /// # 契約
    /// - 後: 欄が無くなり、関数のある番号の値を番号の順に @test(calls_match_the_plain_table)
    ///
    /// 篩型で絞らない: 記録の番地はどの値でも (表を引くだけ)
    #[must_use = "返した後始末は呼ぶ"]
    pub fn fiber_ends(&mut self, record: u32) -> Vec<Cleanup> {
        self.asleep.remove(&record).map(|slots| self.cleanups_of(&slots)).absent(Absent::Unset, Vec::new())
    }

    /// `thread` がファイバーを切り替える。
    ///
    /// # 契約
    /// - 後: 今の欄は `turn.from` の眠った欄になり、`turn.to` の眠った欄が今の欄になる @test(calls_match_the_plain_table)
    ///
    /// 篩型で絞らない: 記録の番地はどの値でも (表を引くだけ)
    pub fn switch(&mut self, thread: T, Turn { from, to }: Turn) {
        if let Some(values) = self.values.remove(&thread) {
            self.asleep.insert(from, values);
        }
        if let Some(values) = self.asleep.remove(&to) {
            self.values.insert(thread, values);
        }
    }

    /// 欄 `slots` の値のうち、後始末の関数のある番号のもの。
    fn cleanups_of(&self, slots: &Slots) -> Vec<Cleanup> {
        slots.values.iter().filter_map(|(index, value)| self.used.get(index).filter(|function| **function != 0).map(|function| (*function, *value))).collect()
    }
}
