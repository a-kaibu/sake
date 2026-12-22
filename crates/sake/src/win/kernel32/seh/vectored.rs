//! ベクタ化されたハンドラ (Windows の RtlpCallVectoredHandlers): 例外の配送は、FS:[0] の連なりより先に例外の
//! ハンドラ (AddVectoredExceptionHandler) を `handler(EXCEPTION_POINTERS)` (stdcall) で並んだ順に呼び、どれかが
//! EXCEPTION_CONTINUE_EXECUTION を答えれば連なりを飛ばして続ける。続けると決まれば (ベクタ化されたハンドラ、
//! 連なりのハンドラ、未処理の例外の関数のどれでも)、続ける時のハンドラ (AddVectoredContinueHandler) を
//! 同じ形で呼んでから CONTEXT で続ける。呼ぶ間、連なりには何も積まない。
//!
//! 順と答えの扱いは Windows 実機で測った (guest/vectored.golden)。

use super::*;

/// ハンドラの一覧。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum List {
    /// 例外のハンドラ (AddVectoredExceptionHandler)。
    Exceptions,
    /// 続ける時のハンドラ (AddVectoredContinueHandler)。
    Continues,
}

/// 一覧の中の置き所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win) enum Place {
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
#[derive(Debug)]
pub(in crate::win) struct Vectored {
    exceptions: BTreeMap<u32, u32>,
    continues: BTreeMap<u32, u32>,
    numbers: Numbers,
}

/// 登録の番号の、使った範囲 (`lowest` 以上 `next` 未満)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    ///
    /// 篩型で絞らない: 範囲はどの値でも (尽きれば `None`)
    #[flux_rs::spec(fn(Self, Place) -> Option<(u32, Numbers)>)]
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

impl Vectored {
    /// 空の一覧。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 二つの一覧が空
    /// - 変える: なし
    /// - 失敗: 何も変えない
    pub(in crate::win) const fn new() -> Vectored {
        Vectored { exceptions: BTreeMap::new(), continues: BTreeMap::new(), numbers: Numbers { lowest: MIDDLE, next: MIDDLE } }
    }

    /// 一覧 `list` の `place` へ `handler` を足し、その番号を返す。
    ///
    /// # 契約
    /// - 拒む: 番号が尽きれば `None`
    /// - 後: `handler` が一覧の先頭か末尾にあり、答えは 0 でなく、今までに返したどの番号とも違う @test(numbers_are_never_reused_and_keep_the_order)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: ハンドラの番地はどの値でも (覚えるだけ)
    #[flux_rs::spec(fn(&mut Self, List, Place, u32) -> Option<u32>)]
    pub(in crate::win) fn add(&mut self, list: List, place: Place, handler: u32) -> Option<u32> {
        let (number, numbers) = self.numbers.give(place)?;
        self.numbers = numbers;
        self.list_mut(list).insert(number, handler);
        Some(number)
    }

    /// 一覧 `list` から番号 `number` の登録を外す。あったかを返す。
    ///
    /// # 契約
    /// - 後: `number` が一覧 `list` にあれば外して真。無ければ (他の一覧の番号も) 偽 @test(numbers_are_never_reused_and_keep_the_order)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (無ければ偽)
    #[flux_rs::spec(fn(&mut Self, List, u32) -> bool)]
    pub(in crate::win) fn remove(&mut self, list: List, number: u32) -> bool {
        self.list_mut(list).remove(&number).is_some()
    }

    /// 一覧 `list` の、`after` より後 (`None` なら先頭) の最初の登録の番号とハンドラ。
    ///
    /// # 契約
    /// - 拒む: 残りが無ければ `None`
    /// - 後: `after` より大きい一番小さい番号とそのハンドラ。`after` がもう一覧に無くてもよい @test(numbers_are_never_reused_and_keep_the_order)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[flux_rs::spec(fn(&Self, List, Option<u32>) -> Option<(u32, u32)>)]
    pub(in crate::win::kernel32) fn following(&self, list: List, after: Option<u32>) -> Option<(u32, u32)> {
        let entries = match list {
            List::Exceptions => &self.exceptions,
            List::Continues => &self.continues,
        };
        let from = after.map_or(core::ops::Bound::Unbounded, core::ops::Bound::Excluded);
        entries.range((from, core::ops::Bound::Unbounded)).next().map(|(number, handler)| (*number, *handler))
    }

    /// 一覧 `list` の表。
    ///
    /// # 契約
    /// - 後: 一覧 `list` の番号からハンドラへの表
    /// - 変える: self
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない (表を選ぶだけ)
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
///
/// 篩型で絞らない: 語はどの値でも (ゲストの答え)
#[flux_rs::spec(fn(u32) -> bool)]
const fn continues(answer: u32) -> bool {
    answer == u32::MAX
}

impl Windows {
    /// `after` より後のベクタ化された例外のハンドラを呼ぶ。残りが無ければ連なりへ進む (続けられない失敗の知らせはプロセスを終える)。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 次のハンドラがあれば EXCEPTION_POINTERS を渡して移り、無ければ連なりの先頭から探す。続けられない失敗の知らせなら、連なりへ進まずにプロセスを例外の番号で終える @test(sake::guests vectored::the_default_host_matches_windows) @test(sake::guests oncefatal::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, Option<u32>) -> Result<(), End>)]
    pub(super) fn vectored_after(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, after: Option<u32>) -> Result<(), End> {
        if let Some(entry) = self.kernel32.vectored.following(List::Exceptions, after) {
            return self.call_vectored(env, thread, at, block, Stage::Vectored, entry);
        }
        if block.kind == Kind::Fatal {
            return self.terminate(env, record);
        }
        if matches!(block.kind, Kind::WideText | Kind::AnsiText) {
            return self.text_caught(env, thread, block, record.address);
        }
        let mut block = block;
        block.stage = Stage::Handler;
        block.current = NO_HANDLER;
        self.search_chain(env, thread, at, block, record)
    }

    /// ベクタ化された例外のハンドラが `answer` を答えた。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、スレッド環境を読めない、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: EXCEPTION_CONTINUE_EXECUTION なら (続けられない例外でも) 続ける時のハンドラへ進み、他は次のハンドラへ進む @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, ExceptionRecord, u32) -> Result<(), End>)]
    pub(super) fn vectored_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, record: ExceptionRecord, answer: u32) -> Result<(), End> {
        if continues(answer) {
            return self.continue_through(env, thread, at, block);
        }
        self.vectored_after(env, thread, at, block, record, Some(block.current))
    }

    /// 続けると決まった: 続ける時のハンドラを先頭から呼び、終われば CONTEXT で続ける。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 続ける時のハンドラがあれば先頭へ移り、無ければ CONTEXT で続ける @test(sake::guests vectored::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block) -> Result<(), End>)]
    pub(super) fn continue_through(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block) -> Result<(), End> {
        self.continuing_after(env, thread, at, block, None)
    }

    /// 続ける時のハンドラが `answer` を答えた。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: EXCEPTION_CONTINUE_EXECUTION なら残りを呼ばずに CONTEXT で続け、他は次の続ける時のハンドラへ進む @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, u32) -> Result<(), End>)]
    pub(super) fn continuing_returned(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, answer: u32) -> Result<(), End> {
        if continues(answer) {
            self.text_finished(env, block)?;
            return self.continue_from(env, thread, block.context);
        }
        self.continuing_after(env, thread, at, block, Some(block.current))
    }

    /// `after` より後の続ける時のハンドラを呼ぶ。残りが無ければ CONTEXT で続ける。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 次のハンドラがあれば EXCEPTION_POINTERS を渡して移り、無ければ CONTEXT で続ける @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックかスレッド環境へ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, Option<u32>) -> Result<(), End>)]
    fn continuing_after(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, after: Option<u32>) -> Result<(), End> {
        if let Some(entry) = self.kernel32.vectored.following(List::Continues, after) {
            return self.call_vectored(env, thread, at, block, Stage::Continuing, entry);
        }
        self.text_finished(env, block)?;
        self.continue_from(env, thread, block.context)
    }

    /// 登録 `(番号, ハンドラ)` を段 `stage` で呼ぶ。連なりには何も積まない。
    ///
    /// # 契約
    /// - 前: `at` は `block` を置いた所 @caller
    /// - 拒む: スレッドの状態が無い、またはスレッドを続けられずプロセスも終えられなければ `End`
    /// - 後: 段と番号を配送の状態に覚え、戻り先と EXCEPTION_POINTERS を置いてハンドラへ移る。置けなければプロセスを例外の番号で終える @test(sake::guests vectored::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — スタックへ書いた後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, Block, Stage, (u32, u32)) -> Result<(), End>)]
    fn call_vectored(&mut self, env: &mut Env<'_>, thread: ThreadId, at: u32, block: Block, stage: Stage, entry: (u32, u32)) -> Result<(), End> {
        let (number, handler) = entry;
        let mut block = block;
        block.stage = stage;
        block.current = number;
        let args = [Self::exception_return_gate(), at.wrapping_add(BLOCK_POINTERS)];
        self.enter_guest(env, thread, at, &block, handler, (&args, &[]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 番号は二つの一覧を通じて二度使わず、番号の順が呼ぶ順で、外した番号の後も続きから探せる。
    #[test]
    fn numbers_are_never_reused_and_keep_the_order() {
        let mut vectored = Vectored::new();
        let mut order: Vec<(u32, u32)> = Vec::new();
        let mut given = std::collections::BTreeSet::new();
        for step in 0..200u32 {
            let place = if step % 3 == 0 { Place::First } else { Place::Last };
            let number = vectored.add(List::Exceptions, place, step).unwrap_or(0);
            assert!(number != 0 && given.insert(number));
            match place {
                Place::First => order.insert(0, (number, step)),
                Place::Last => order.push((number, step)),
            }
            let other = vectored.add(List::Continues, place, step).unwrap_or(0);
            assert!(other != 0 && given.insert(other));
            assert!(!vectored.remove(List::Exceptions, other));
            if step % 5 == 4 {
                let (gone, _) = order.remove(order.len() / 2);
                let rest = order.iter().copied().find(|(number, _)| *number > gone);
                assert!(vectored.remove(List::Exceptions, gone));
                assert!(!vectored.remove(List::Exceptions, gone));
                assert_eq!(vectored.following(List::Exceptions, Some(gone)), rest);
            }
        }
        let mut seen = Vec::new();
        let mut after = None;
        while let Some(entry) = vectored.following(List::Exceptions, after) {
            seen.push(entry);
            after = Some(entry.0);
        }
        assert_eq!(seen, order);
    }
}

#[cfg(kani)]
mod proofs;
