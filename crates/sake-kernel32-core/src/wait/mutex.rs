//! mutex の持ち主と数。持ち主が無いときだけ 1 になる合図は呼び出し側が持ち、ここは型引数の識別 `S` として預かるだけ。Windows 実機との
//! 照合は sake の guest/mutex.c・guest/namedmutex.c の縦断試験。

use sake_save::Save;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 一つの mutex。
#[derive(Debug, Save)]
pub struct Mutex<S> {
    /// 持ち主が無いときだけ 1 の合図。
    #[save(1)]
    signal: S,
    /// 持ち主のスレッド ID。
    #[save(2)]
    owner: Option<u32>,
    /// 持ち主が持った回数。
    #[save(3)]
    recursion: u32,
    /// 持ち主が持ったまま終わり、まだ誰も持っていない。
    #[save(4)]
    abandoned: bool,
    /// 合図を待っているスレッドの数。
    #[save(5)]
    waiters: u32,
}

/// 持ち主になったときの知らせ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Taken {
    /// 持ち主が放した後か、誰も持ったことが無い。
    Released,
    /// 前の持ち主が持ったまま終わった (一度だけ知らせる)。
    Abandoned,
}

/// 一度放した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[must_use = "持ち主が無くなれば合図を 1 にする"]
pub enum Gave {
    /// まだ持っている。
    Held,
    /// 持ち主が無くなった。
    Freed,
}

/// 放せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 持ち主でない。
    NotOwner,
    /// 持ち主なのに持った回数が 0 (起きない状態)。
    NoCount,
}

impl<S: Copy> Mutex<S> {
    /// 合図 `signal` の mutex。`owner` があれば、そのスレッドが一度持つ。
    ///
    /// # 契約
    /// - 後: `owner` が持ち主で数は 1、無ければ持ち主が無く数は 0 @test(calls_match_the_stack_model)
    ///
    /// 篩型で絞らない: 番号はどの値でも (覚えるだけ)
    #[must_use]
    pub const fn new(signal: S, owner: Option<u32>) -> Mutex<S> {
        let recursion = match owner {
            Some(_) => 1,
            None => 0,
        };
        Mutex { signal, owner, recursion, abandoned: false, waiters: 0 }
    }

    /// 持ち主が無いときだけ 1 の合図。
    ///
    /// # 契約
    /// - 後: 作ったときの合図 @test(calls_match_the_stack_model)
    #[must_use]
    pub const fn signal(&self) -> S {
        self.signal
    }

    /// スレッド `me` が持ち主か (持ち主は待たずに重ねて持てる)。
    ///
    /// # 契約
    /// - 後: 持ち主が `me` なら真 @test(calls_match_the_stack_model)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub fn held_by(&self, me: u32) -> bool {
        self.owner == Some(me)
    }

    /// 持ち主がもう一度持つ。
    ///
    /// # 契約
    /// - 前: 呼び出したスレッドが持ち主 ([`Mutex::held_by`]) @caller
    /// - 拒む: 2^32 回重ねて持つなら `None` (数は変えない)
    /// - 後: 持った数が一つ増える @test(calls_match_the_stack_model) @test(the_count_does_not_wrap)
    #[must_use]
    pub const fn hold_again(&mut self) -> Option<()> {
        match self.recursion.checked_add(1) {
            Some(more) => {
                self.recursion = more;
                Some(())
            }
            None => None,
        }
    }

    /// 合図を取ったスレッド `me` が持ち主になる。
    ///
    /// # 契約
    /// - 前: 合図を取った @caller
    /// - 後: 持ち主は `me`、数は 1、捨てられた印は消え、印が立っていれば [`Taken::Abandoned`] @test(calls_match_the_stack_model)
    ///
    /// 篩型で絞らない: 番号はどの値でも (持ち主にするだけ)
    #[must_use]
    pub const fn take(&mut self, me: u32) -> Taken {
        self.owner = Some(me);
        self.recursion = 1;
        if core::mem::replace(&mut self.abandoned, false) { Taken::Abandoned } else { Taken::Released }
    }

    /// スレッド `me` が一度放す。
    ///
    /// # 契約
    /// - 拒む: 持ち主が `me` でなければ [`Refused::NotOwner`] (何も変えない)
    /// - 後: 持った数が一つ減り、0 になれば持ち主が無い @kani(mutex_released) @test(calls_match_the_stack_model)
    ///
    /// 篩型で絞らない: スレッド ID と数はどの値でも (比べて一つ引くだけ)
    pub fn release(&mut self, me: u32) -> Result<Gave, Refused> {
        if self.owner != Some(me) {
            return Err(Refused::NotOwner);
        }
        self.recursion = self.recursion.checked_sub(1).ok_or(Refused::NoCount)?;
        if self.recursion != 0 {
            return Ok(Gave::Held);
        }
        self.owner = None;
        Ok(Gave::Freed)
    }

    /// 終わったスレッド `id` が持ち主なら捨てて、真を返す (呼び出し側が合図を 1 にする)。
    ///
    /// # 契約
    /// - 後: 持ち主が `id` なら持ち主が無くなり、数は 0、捨てられた印が立つ。他は何も変えない @test(calls_match_the_stack_model)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub fn abandon(&mut self, id: u32) -> bool {
        if self.owner != Some(id) {
            return false;
        }
        self.owner = None;
        self.recursion = 0;
        self.abandoned = true;
        true
    }

    /// スレッドが合図を待ち始めた。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドの数が溢れれば `None`
    /// - 後: 待つスレッドの数が一つ増える @test(calls_match_the_stack_model)
    #[must_use]
    pub const fn enter_wait(&mut self) -> Option<()> {
        match self.waiters.checked_add(1) {
            Some(more) => {
                self.waiters = more;
                Some(())
            }
            None => None,
        }
    }

    /// 待っていたスレッドが待つのをやめた (解けたか、時間切れか、終わった)。
    ///
    /// # 契約
    /// - 拒む: 待つスレッドの数が 0 なら `None`
    /// - 後: 待つスレッドの数が一つ減る @test(calls_match_the_stack_model)
    #[must_use]
    pub const fn leave_wait(&mut self) -> Option<()> {
        match self.waiters.checked_sub(1) {
            Some(less) => {
                self.waiters = less;
                Some(())
            }
            None => None,
        }
    }

    /// 合図を待っているスレッドがあるか (ある mutex は閉じられない)。
    ///
    /// # 契約
    /// - 後: 待つスレッドの数が 0 でなければ真 @test(calls_match_the_stack_model)
    #[must_use]
    pub const fn waited(&self) -> bool {
        self.waiters != 0
    }
}
