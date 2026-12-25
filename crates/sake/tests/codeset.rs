//! 縦断 (レビュー kome 3d324ba §2): 複数のプロセスの速い経路の表と、翻訳したコードの全ての破棄。
//! 実際の kome の Kernel と SoftTlb、sake の Backings と Memory を通し、翻訳したブロックが行うのと同じ照合で
//! 表を読む。

#[cfg(test)]
mod codeset {
    use kome::{AddrWidth, BackingOffset, GuestAddr, GuestRange, InstanceId, Kernel, Limits, MapSource, PageSize, ProcessId, Prot, Start, WorkerId};
    use sake::mem::{Backings, Memory};
    use sake_guestmem::Page;
    use sake_guestmem::backing::Backing;
    use sake_guestmem::region::VecRegion;

    const PAGE: u64 = 1 << sake_guestmem::PAGE_BITS;

    /// 速い経路の表で `addr` への書き込みが当たるか。翻訳したブロックが行う照合と同じ: 項目は
    /// `(addr >> 12) mod 項目数` で、項目の二語めが頁の先頭と等しければ当たる。
    fn writes_fast(memory: &Memory<'_>, addr: u32) -> bool {
        let Some(fast) = Backing::<u32, Page>::fast(memory) else { return false };
        let slots = fast.table.slots();
        let mut words = vec![0u8; usize::try_from(slots).unwrap().checked_mul(12).unwrap()];
        assert!(fast.table.copy_to(&mut words));
        let at = usize::try_from((addr >> 12) & slots.wrapping_sub(1)).unwrap().checked_mul(12).and_then(|at| at.checked_add(4)).unwrap();
        u32::from_le_bytes(words[at..].first_chunk::<4>().copied().unwrap()) == addr & !0xFFF
    }

    /// 実際の kome の Kernel (上限 `limits`) に `N` 個のプロセスを作り、最初のプロセスが作った `bytes` バイトの
    /// 実体を全てのプロセスが持ち、sake の Backings と内容の領域に載せる。その実体を先頭から見せる対応の元を返す。
    fn shared<const N: usize>(limits: Limits, bytes: u64) -> (Kernel, [ProcessId; N], Backings, VecRegion, MapSource) {
        let mut kernel = Kernel::new(InstanceId::new(1), limits).unwrap().0;
        let page = PageSize::new(PAGE).unwrap();
        let processes: [ProcessId; N] = core::array::from_fn(|_| kernel.create_process(AddrWidth::Bits32, page).unwrap().0);
        let b = kernel.create_backing(processes[0], bytes).unwrap();
        for &process in &processes[1..] {
            kernel.retain_backing(process, b).unwrap();
        }
        let mut backings = Backings::new(&mut kernel, 1 << 32).unwrap();
        let mut region = VecRegion::default();
        backings.insert(&mut region, b, bytes).unwrap();
        (kernel, processes, backings, region, MapSource::Backing { backing: b, offset: BackingOffset::new(0) })
    }

    /// 縦断 (レビュー kome 3d324ba §2): 二つのプロセスが同じ実体を見せ、一方 (runner) がコードを翻訳し、
    /// 全てのコードを捨ててから別の頁を翻訳し直す、を繰り返す。もう一方 (writer) の表は、捨てる前に書ける
    /// ようにした頁が新しくコードになれば、次のアクセスからその頁へ速い経路で書けず、コードでなくなった頁は
    /// 載せ直せば速い経路で書ける。集まりは作り直さずに空にし (識別と番号は続く)、アクセスを作るたびに
    /// 表を合わせる。
    #[test]
    fn a_table_left_behind_by_another_process_never_writes_to_code_after_a_full_discard() {
        let (mut kernel, [writer, runner], mut backings, mut region, source) = shared(Limits::DEFAULT, 2 * PAGE);
        backings.map(&mut kernel, writer, GuestRange::new(GuestAddr::new(0x10000), 2 * PAGE).unwrap(), source, Prot::READ_WRITE).unwrap();
        backings.map(&mut kernel, runner, GuestRange::new(GuestAddr::new(0x40000), 2 * PAGE).unwrap(), source, Prot::READ_EXECUTE).unwrap();
        // writer から見た実体の頁 0 と 1、runner から見た同じ二頁。
        let written = [0x10000u32, 0x11000];
        let run = [Page::of(0x40000), Page::of(0x41000)];
        let base = Some(0);
        for round in 0..6usize {
            let (code, other) = (round % 2, 1 - round % 2);
            // 全てのコードを捨て、頁 `code` を翻訳し直す。
            let mut running = Memory::new(&kernel, runner, &mut backings, &mut region).with_blocks(base);
            Backing::<u32, Page>::release_code(&mut running);
            assert!(running.protect_code(run[code]), "{round}");
            let mut writing = Memory::new(&kernel, writer, &mut backings, &mut region).with_blocks(base);
            assert!(!writes_fast(&writing, written[code]), "{round}: 翻訳し直したコードの頁へ速い経路で書ける");
            Backing::<u32, Page>::missed(&mut writing, written[code], true);
            assert!(!writes_fast(&writing, written[code]), "{round}: コードの頁を書き込みで載せた");
            // コードでなくなった頁は、載せ直せば書ける。
            Backing::<u32, Page>::missed(&mut writing, written[other], true);
            assert!(writes_fast(&writing, written[other]), "{round}: コードでない頁が速い経路に載らない");
            // 次のアクセスでも、合わせても書ける項目は残り、コードの頁は書けないまま。
            let writing = Memory::new(&kernel, writer, &mut backings, &mut region).with_blocks(base);
            assert_eq!((writes_fast(&writing, written[code]), writes_fast(&writing, written[other])), (false, true), "{round}");
        }
    }

    /// 既に翻訳したコードの頁をもう一度守っても (同じ頁の次のブロックを訳すたびに起きる)、表は変わらず、頁は書けないまま。
    #[test]
    fn a_page_already_holding_code_is_protected_again_without_touching_the_table() {
        let (mut kernel, [writer], mut backings, mut region, source) = shared(Limits::DEFAULT, PAGE);
        backings.map(&mut kernel, writer, GuestRange::new(GuestAddr::new(0x10000), PAGE).unwrap(), source, Prot::READ_WRITE_EXECUTE).unwrap();
        let mut memory = Memory::new(&kernel, writer, &mut backings, &mut region).with_blocks(Some(0));
        Backing::<u32, Page>::missed(&mut memory, 0x10000, true);
        assert!(writes_fast(&memory, 0x10000));
        assert!(memory.protect_code(Page::of(0x10000)));
        assert!(!writes_fast(&memory, 0x10000));
        let epoch = Backing::<u32, Page>::fast(&memory).unwrap().table.epoch();
        assert!(memory.protect_code(Page::of(0x10000)));
        assert_eq!(Backing::<u32, Page>::fast(&memory).unwrap().table.epoch(), epoch);
        assert!(!writes_fast(&memory, 0x10000));
    }

    /// 表へ知らせずに変えたアドレス空間 (写しからの復元・プロセスの終了と同じく、通知の無い `unmap`) は、
    /// 次にアクセスを作るときに表を合わせて捨てる: 外した頁へ速い経路で書けない。
    #[test]
    fn a_change_the_table_was_not_told_about_is_dropped_before_the_next_access() {
        let (mut kernel, [writer], mut backings, mut region, source) = shared(Limits::DEFAULT, PAGE);
        let range = GuestRange::new(GuestAddr::new(0x10000), PAGE).unwrap();
        backings.map(&mut kernel, writer, range, source, Prot::READ_WRITE).unwrap();
        let mut writing = Memory::new(&kernel, writer, &mut backings, &mut region).with_blocks(Some(0));
        Backing::<u32, Page>::missed(&mut writing, 0x10000, true);
        assert!(writes_fast(&writing, 0x10000), "書ける頁が速い経路に載らない");
        kernel.unmap(writer, range).unwrap();
        let writing = Memory::new(&kernel, writer, &mut backings, &mut region).with_blocks(Some(0));
        assert!(!writes_fast(&writing, 0x10000), "知らせずに外した頁へ速い経路で書ける");
    }

    /// 縦断 (自前レビュー kome 282563c §N1): コードの頁は、それを翻訳する実行の中からだけ守れる。実行が一つでも
    /// あれば、実行の外のアクセス (互換層のサービス) からは守らない。自分の実行の中からなら守れ、別のプロセスの
    /// 実行も動いていれば、まだコードでない頁は守らない (他の実行が古い表で書き込みうる)。既に守った頁は、守った時に
    /// どの表も書き込みの側を空けているので、守られたままと答える。
    #[test]
    fn code_is_protected_from_inside_the_run_that_translates_it() {
        let (mut kernel, [runner, other], mut backings, mut region, source) = shared(Limits::DEFAULT.with_workers(2), 2 * PAGE);
        backings.map(&mut kernel, runner, GuestRange::new(GuestAddr::new(0x40000), 2 * PAGE).unwrap(), source, Prot::READ_EXECUTE).unwrap();
        kernel.create_thread(runner, Start::Ready).unwrap();
        let permit = kernel.grant(WorkerId::new(0)).unwrap().unwrap();
        assert_eq!(permit.process(), runner);
        // 実行の外からは守らない。
        let mut outside = Memory::new(&kernel, runner, &mut backings, &mut region).with_blocks(Some(0));
        assert!(!outside.protect_code(Page::of(0x40000)), "実行がある間に、実行の外から守った");
        // 自分の実行の中からなら守る。
        let mut inside = Memory::new(&kernel, runner, &mut backings, &mut region).with_blocks(Some(0)).in_run(&permit);
        assert!(inside.protect_code(Page::of(0x40000)), "自分の実行の中から守れない");
        // 別のプロセスの実行も動いていれば守らない。
        kernel.create_thread(other, Start::Ready).unwrap();
        let second = kernel.grant(WorkerId::new(1)).unwrap().unwrap();
        assert_eq!(second.process(), other);
        let mut crowded = Memory::new(&kernel, runner, &mut backings, &mut region).with_blocks(Some(0)).in_run(&permit);
        assert!(!crowded.protect_code(Page::of(0x41000)), "別の実行が動いている間に守った");
        assert!(crowded.protect_code(Page::of(0x40000)), "既に守った頁が守られていない");
    }
}
