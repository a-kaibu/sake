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
    /// 切り離してある。
    Detached,
}

/// 片付けるスタック。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stack {
    /// 始まりの番地。
    pub base: u64,
    /// 大きさ。
    pub size: u64,
}

/// `pthread_join` の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Joined {
    /// 終わっていた。戻り値と、片付けるスタックの始まり。
    Over {
        /// スレッドの戻り値。
        value: u64,
        /// 片付けるスタック。
        stack: Stack,
    },
    /// まだ終わっていない。
    Running,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry {
    id: Id,
    stack: Stack,
    joiner: Option<Id>,
    value: Option<u64>,
    detached: bool,
}

/// 最初のスレッドの後に作ったスレッド。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Threads {
    entries: Vec<Entry>,
    /// 最初のスレッドを切り離した。
    first_detached: bool,
}

impl Threads {
    /// 走っているスレッド `id` を、そのスタックと共に足す。
    pub fn add(&mut self, id: Id, stack: Stack) {
        self.entries.push(Entry { id, stack, joiner: None, value: None, detached: false });
    }

    fn entry(&mut self, id: Id) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|entry| entry.id == id)
    }

    /// `id` が最初のスレッドの後に作ったスレッドか。
    #[must_use]
    pub fn created(&self, id: Id) -> bool {
        self.entries.iter().any(|entry| entry.id == id)
    }

    /// 作ったスレッド `id` のスタックの大きさ。
    #[must_use]
    pub fn size_of(&self, id: Id) -> Option<u64> {
        self.entries.iter().find(|entry| entry.id == id).map(|entry| entry.stack.size)
    }

    /// スレッド `id` が `value` を返して終わる。切り離してあれば表から除き、片付けるスタックを返す。
    ///
    /// # 契約
    /// - 後: 切り離したスレッドのスタックは一度だけ返る @test(a_detached_stack_is_given_back_in_either_order)
    pub fn finish(&mut self, id: Id, value: u64) -> Option<Stack> {
        let entry = self.entry(id)?;
        entry.value = Some(value);
        let stack = entry.stack;
        if !entry.detached {
            return None;
        }
        self.entries.retain(|entry| entry.id != id);
        Some(stack)
    }

    /// `pthread_detach(target)`。終わっていたスレッドは表から除き、片付けるスタックを返す。
    ///
    /// # 契約
    /// - 拒む: 切り離し済みは [`Refused::Detached`]、無いスレッドは [`Refused::NoThread`]、待っているスレッドがあれば
    ///   [`Refused::Taken`] @test(a_detached_stack_is_given_back_in_either_order)
    ///
    /// # Errors
    /// [`Refused`] の通り。
    pub fn detach(&mut self, target: Id) -> Result<Option<Stack>, Refused> {
        if target == Id::default() {
            return if std::mem::replace(&mut self.first_detached, true) { Err(Refused::Detached) } else { Ok(None) };
        }
        let entry = self.entry(target).ok_or(Refused::NoThread)?;
        if entry.detached {
            return Err(Refused::Detached);
        }
        if entry.joiner.is_some() {
            return Err(Refused::Taken);
        }
        entry.detached = true;
        let (stack, over) = (entry.stack, entry.value.is_some());
        if !over {
            return Ok(None);
        }
        self.entries.retain(|entry| entry.id != target);
        Ok(Some(stack))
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
        if entry.detached {
            return Err(Refused::Detached);
        }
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
