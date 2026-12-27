//! スレッドの表と待ち合わせ (`pthread_create`・`pthread_join`)。値は kikizake の組 dynamic。

/// 他に実行待ちのスレッドがあるとき、一つのスレッドが続けて実行できる命令の数。
pub const QUANTUM: u64 = 10_000;
/// 作ったスレッドのスタックの大きさ (512 KiB)。
pub const STACK: u64 = 512 << 10;
/// スタックの下の、何も置かない所の大きさ。触れると SIGSEGV になる。
pub const GUARD: u64 = 16 << 10;

/// `pthread_t`。作ったスレッドのものは、そのスタックの上端。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(pub u64);

impl Default for Id {
    /// 最初のスレッドのもの (作ったスレッドのスタックの上端と重ならない、実行ファイルのスタックの上端)。
    fn default() -> Id {
        Id(0x7FF7_BFF0_0000)
    }
}

/// `pthread_join` が受けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// そのスレッドは無い (ESRCH)。
    NoThread,
    /// 自分を待つ (EDEADLK)。
    Itself,
    /// 他のスレッドが待っている (EINVAL)。
    Taken,
}

/// `pthread_join` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joined {
    /// 終わっていた。戻り値と、片付けるスタックの始まり。
    Over {
        /// スレッドの戻り値。
        value: u64,
        /// スタックの始まり。
        stack: u64,
    },
    /// まだ終わっていない。
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    id: Id,
    stack: u64,
    joiner: Option<Id>,
    value: Option<u64>,
}

/// 最初のスレッドの後に作ったスレッド。
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Threads {
    entries: Vec<Entry>,
}

impl Threads {
    /// 走っているスレッド `id` を、スタックの始まり `stack` と共に足す。
    pub fn add(&mut self, id: Id, stack: u64) {
        self.entries.push(Entry { id, stack, joiner: None, value: None });
    }

    fn entry(&mut self, id: Id) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    /// `id` が最初のスレッドの後に作ったスレッドか。
    #[must_use]
    pub fn created(&self, id: Id) -> bool {
        self.entries.iter().any(|entry| entry.id == id)
    }

    /// スレッド `id` が `value` を返して終わる。
    pub fn finish(&mut self, id: Id, value: u64) {
        if let Some(entry) = self.entry(id) {
            entry.value = Some(value);
        }
    }

    /// `current` が `target` を待つ。終わっていれば表から除く。
    ///
    /// # 契約
    /// - 拒む: 自分、無いスレッド、他が待っているスレッドは [`Refused`]
    /// - 後: 終わったスレッドの戻り値は一度だけ返る @test(a_value_is_joined_once)
    ///
    /// # Errors
    /// [`Refused`] の通り。
    pub fn join(&mut self, current: Id, target: Id) -> Result<Joined, Refused> {
        if current == target {
            return Err(Refused::Itself);
        }
        let entry = self.entry(target).ok_or(Refused::NoThread)?;
        if entry.joiner.is_some_and(|joiner| joiner != current) {
            return Err(Refused::Taken);
        }
        entry.joiner = Some(current);
        let Some(value) = entry.value else { return Ok(Joined::Running) };
        let stack = entry.stack;
        self.entries.retain(|entry| entry.id != target);
        Ok(Joined::Over { value, stack })
    }
}

#[cfg(test)]
mod tests;
