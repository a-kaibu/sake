//! 動いている途中の機械の、読み書きと答え。

use super::*;

impl Machine {
    /// ブロック `block` を実行量 `budget` で呼び、返るまで、中断したアクセスにゲストのメモリで答える。書き込みは、状態の記憶が
    /// 指す走っているブロック (入口のブロック `code` か、`chain` につないだブロック) に照らす。見張った頁を書いたら、その場で
    /// つなぎを全て外す。
    #[flux_rs::spec(fn<A, P, B>(&mut Self, Block, u64, &mut B, Running<A, P>, &Chain<A, P>) -> Result<Outcome<A>, Failure>)]
    pub(crate) fn run<A: Placed, P: PageOf<A>, B: Backing<A, P>>(&mut self, block: Block, budget: u64, bus: &mut B, code: Running<A, P>, chain: &Chain<A, P>) -> Result<Outcome<A>, Failure> {
        if self.broken {
            return Err(Failure::Unlink);
        }
        self.copy_table(bus)?;
        let (mut fault, mut unlinked) = (None, false);
        let mut turn = self.begin(block, budget)?;
        loop {
            match turn {
                Turn::Done(code) => return Ok(Outcome { code, fault, unlinked }),
                Turn::Asked(access, trap) => {
                    // 答えるときは Store を借りていない (ゲストのメモリの領域も同じ Store の中にある)。
                    let running = if access.load { code.clone() } else { self.writing(&code, chain)? };
                    let answer = self.answer(access, bus, running, A::SCRATCH)?;
                    if answer.watched {
                        self.clear()?;
                        unlinked = true;
                    }
                    fault = answer.fault.or(fault);
                    turn = self.resume(trap, answer.status)?;
                }
            }
        }
    }

    /// 書き込みを行ったブロックの命令。
    fn writing<A: Placed, P: PageOf<A>>(&self, code: &Running<A, P>, chain: &Chain<A, P>) -> Result<Running<A, P>, Failure> {
        let running = A::running(self)?;
        if running == code.span.first.start { Ok(code.clone()) } else { chain.running(running).ok_or(Failure::State) }
    }

    /// `block` を実行量 `budget` で呼び始める。
    fn begin<A: Copy + fmt::Debug + Send + Sync + 'static>(&self, block: Block, budget: u64) -> Result<Turn<A>, Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        turn(block.0.call_resumable(&mut shared.store, i64::clamped(budget))?)
    }

    /// 中断した呼び出しに `status` を答えて続ける。
    fn resume<A: Copy + fmt::Debug + Send + Sync + 'static>(&self, trap: TypedResumableCallHostTrap<i32>, status: i32) -> Result<Turn<A>, Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        turn(trap.resume(&mut shared.store, &[Val::I32(status)])?)
    }

    /// 中断したアクセスにゲストのメモリで答える。書き込みは、走っているブロックの命令 `running` に照らす。
    fn answer<A: Address, P: PageOf<A>, B: Backing<A, P>>(&mut self, access: Access<A>, bus: &mut B, running: Running<A, P>, scratch: Scratch) -> Result<Answer<A>, Failure> {
        if access.len > scratch.bytes {
            return Err(Failure::State);
        }
        // 受け渡しの領域より長いアクセスは無いので、呼び出しごとに確保せず固定の長さの配列を使う。
        let mut storage = [0u8; SCRATCH_LEN];
        let len = usize::try_from(access.len).map_err(|_| Failure::State)?;
        let buffer = storage.get_mut(..len).ok_or(Failure::State)?;
        let fills = sake_wasm::abi::fills(len);
        if access.load {
            let read = bus.load(access.addr, buffer);
            if read.is_ok() {
                self.state_write(scratch.at, buffer)?;
                if fills {
                    self.missed(bus, access.addr, false)?;
                }
            }
            return Ok(Answer { status: i32::from(read.is_err()), fault: read.err(), watched: false });
        }
        self.state_read(scratch.at, buffer)?;
        let epoch = bus.watch_epoch();
        let written = bus.store(access.addr, buffer);
        let watched = bus.watch_epoch() != epoch;
        if fills && written.is_ok() {
            self.missed(bus, access.addr, true)?;
        }
        Ok(Answer { status: Stored::of(&written, access.addr, access.len, running, bus).number(), fault: written.err(), watched })
    }

    /// 状態の記憶の `at` から `out` の長さだけ読む。
    #[flux_rs::spec(fn(&Self, u32, &mut [u8]) -> Result<(), Failure>)]
    pub(crate) fn state_read(&self, at: u32, out: &mut [u8]) -> Result<(), Failure> {
        let shared = self.shared.cell.try_borrow().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        let end = at.checked_add(out.len()).ok_or(Failure::State)?;
        // 範囲を先に確かめ、失敗では `out` に書かない。
        let bytes = self.memory.data(&shared.store).get(at..end).ok_or(Failure::State)?;
        out.copy_from_slice(bytes);
        Ok(())
    }

    /// 状態の記憶の `at` から `data` を書く。
    pub(crate) fn state_write(&self, at: u32, data: &[u8]) -> Result<(), Failure> {
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        let at = usize::try_from(at).map_err(|_| Failure::State)?;
        let end = at.checked_add(data.len()).ok_or(Failure::State)?;
        // 範囲を先に確かめ、失敗では何も書かない。
        let Some(bytes) = self.memory.data_mut(&mut shared.store).get_mut(at..end) else { return Err(Failure::State) };
        bytes.copy_from_slice(data);
        Ok(())
    }

    /// 状態の記憶の `at` からの 4 バイト。
    pub(crate) fn word(&self, at: u32) -> Result<u32, Failure> {
        let mut bytes = [0; 4];
        self.state_read(at, &mut bytes)?;
        Ok(u32::from_le_bytes(bytes))
    }

    /// 状態の記憶の `at` からの 8 バイト。
    pub(crate) fn word64(&self, at: u32) -> Result<u64, Failure> {
        let mut bytes = [0; 8];
        self.state_read(at, &mut bytes)?;
        Ok(u64::from_le_bytes(bytes))
    }

    /// 速い経路の表の写しを `env.guest` の先頭へ書く。ブロックは呼び出しの間これを引く。表が無い、
    /// 項目の数が違う、または表の領域がこの実行器の領域でなければ、何も載っていない表
    /// ([`Setup::never`]) にする (全てのアクセスが遅い経路を通る)。前に写した表と同じメモリ・同じ番地・
    /// 同じ変更の番号 ([`sake_guestmem::backing::FastTable::epoch`]) なら、写しは今も同じなので写し直さない
    /// (ブロックの呼び出しごとに表の全体を写さない)。
    ///
    /// # 契約
    /// - 拒む: Store を借りられない、または `env.guest` が表の写しより短ければ失敗
    /// - 後: `env.guest` の先頭に `bus` の速い経路の表の写しがある。使えない表なら何も載っていない表。写したものを self.copied に覚える @test(sake-wasm::differential fast::a_loop_over_data_takes_the_fast_path)
    /// - 失敗: 変えうる self.copied, self.shared — 借りるだけで、表の写しの範囲が無ければ書く前に失敗する (wasmi の `data_mut` は貸すだけ)。覚えは写す前に消す
    fn copy_table<A, P, B: Backing<A, P>>(&mut self, bus: &B) -> Result<(), Failure> {
        let (ours, wanted) = shown(bus, self.setup.region_at);
        if wanted == self.copied {
            return Ok(());
        }
        self.copied = Copied::Nothing;
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        let slots = usize::try_from(TLB_SLOTS).map_err(|_| Failure::State)?;
        let bytes = self.setup.never.len();
        let out = guest.data_mut(&mut *store).get_mut(..slots.saturating_mul(bytes)).ok_or(Failure::State)?;
        if ours.is_some_and(|fast| fast.table.copy_to(out)) {
            self.copied = wanted;
        } else {
            for (byte, never) in out.iter_mut().zip(self.setup.never.iter().cycle()) {
                *byte = *never;
            }
            self.copied = Copied::Never;
        }
        Ok(())
    }

    /// 速い経路で外れて遅い経路で答えたアクセス ([`sake_wasm::abi::fills`]) の頁を表に載せ、写しを書き直す。
    ///
    /// # 契約
    /// - 拒む: 表の写しを書けなければ失敗
    /// - 後: `addr` の頁を `bus` の速い経路の表に載せ、写しを表と同じにする。写しが載せる前の表と同じで、一つの項目しか変わっていなければ、その項目だけを写す @test(sake-wasm::differential fast::optimized_blocks_with_the_fast_path_run_the_same)
    /// - 失敗: 変えうる bus, self.copied — 表に載せた後に写しを書けないことがある。表は正しく、写しが古いだけ (覚えは消えているので、次に写し直す)
    /// - 順序: 表に載せてから写す
    #[flux_rs::spec(fn<A, P, B>(&mut Self, &mut B, A, bool) -> Result<(), Failure>)]
    fn missed<A, P, B: Backing<A, P>>(&mut self, bus: &mut B, addr: A, write: bool) -> Result<(), Failure> {
        let current = shown(bus, self.setup.region_at).1 == self.copied;
        let Filled::Only(slot) = bus.missed(addr, write) else { return self.copy_table(bus) };
        let (Some(fast), wanted) = shown(bus, self.setup.region_at) else { return self.copy_table(bus) };
        if !current {
            return self.copy_table(bus);
        }
        let bytes = self.setup.never.len();
        let at = usize::try_from(slot).ok().and_then(|slot| slot.checked_mul(bytes)).ok_or(Failure::State)?;
        let end = at.checked_add(bytes).ok_or(Failure::State)?;
        let mut shared = self.shared.cell.try_borrow_mut().map_err(|_| Failure::State)?;
        let Shared { store, guest } = &mut *shared;
        let out = guest.data_mut(&mut *store).get_mut(at..end).ok_or(Failure::State)?;
        if fast.table.copy_entry(slot, out) {
            self.copied = wanted;
            return Ok(());
        }
        drop(shared);
        self.copy_table(bus)
    }
}
