//! まだ書いていないページの覚え書きの性質。ページの番地の集まりに同じ操作をした、小さなモデルと比べる。

use std::collections::BTreeSet;

use kome::{AddrWidth, BackingId, InstanceId, Kernel, Limits, PageSize, ProcessId, Prot};
use proptest::prelude::{Just, ProptestConfig, Strategy, any, prop, prop_assert_eq, prop_oneof, proptest};

use super::{Copies, copy_protect};
use sake_guestmem::PAGE;

/// イメージの大きさ (ページ。覚え書きの語二つ分)。
const PAGES: u32 = 128;

/// 二つのプロセスと、その各々に置いた二つのイメージの実体と先頭。
fn images() -> Vec<(ProcessId, BackingId, u32)> {
    let mut kernel = Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0;
    let size = PageSize::new(u64::from(PAGE)).unwrap();
    let mut out = Vec::new();
    for _ in 0..2 {
        let (process, _) = kernel.create_process(AddrWidth::Bits32, size).unwrap();
        for base in [0x40_0000, 0x40_0000 + PAGES * PAGE] {
            out.push((process, kernel.create_backing(process, u64::from(PAGES * PAGE)).unwrap(), base));
        }
    }
    out
}

/// 覚え書きへの操作。
#[derive(Clone, Debug)]
enum Op {
    /// イメージの、先頭からの番地から何バイトか書く。
    Wrote(usize, u32, usize),
    /// プロセスが終わる。
    Forget(usize),
}

fn op() -> impl Strategy<Value = Op> {
    let start = prop_oneof![0..PAGES * PAGE, (0..PAGES).prop_map(|page| page * PAGE), (1..PAGES).prop_map(|page| page * PAGE - 1)];
    prop_oneof![
        9 => (0..4usize, start, prop_oneof![1..5usize, 1..0x5000usize]).prop_map(|(image, start, len)| Op::Wrote(image, start, len)),
        1 => (0..4usize).prop_map(Op::Forget),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 書いたページだけが覚え書きから消え、同じ答えの続く範囲は、一ページずつ見た範囲と同じ。
    #[test]
    fn the_notes_match_a_set_of_pages(
        masks in prop::collection::vec(prop::collection::vec(prop_oneof![any::<u64>(), Just(0), Just(u64::MAX)], 2), 4),
        ops in prop::collection::vec(op(), 0..12),
        asked in prop::collection::vec((0..4usize, 0..PAGES, 0..PAGES * PAGE), 8),
    ) {
        let images = images();
        let mut copies = Copies::default();
        let mut model: BTreeSet<(usize, u32)> = BTreeSet::new();
        // 覚えるページの無いイメージは、はじめから載らない。プロセスの終わったイメージも載らない。
        let mut listed: BTreeSet<usize> = BTreeSet::new();
        for (index, (&(process, backing, base), mask)) in images.iter().zip(&masks).enumerate() {
            model.extend((0..PAGES).filter(|page| mask[usize::try_from(page / 64).unwrap()] >> (page % 64) & 1 != 0).map(|page| (index, page)));
            if mask.iter().any(|bits| *bits != 0) { listed.insert(index); }
            copies.defer(process, backing, base, mask.clone());
        }
        for op in ops {
            match op {
                Op::Wrote(image, start, len) => {
                    copies.wrote(images[image].1, u64::from(start), len);
                    let end = u64::from(start) + u64::try_from(len).unwrap();
                    model.retain(|&(index, page)| index != image || u64::from(page * PAGE) >= end || u64::from((page + 1) * PAGE) <= u64::from(start));
                }
                Op::Forget(image) => {
                    copies.forget(images[image].0);
                    model.retain(|(index, _)| images[*index].0 != images[image].0);
                    listed.retain(|index| images[*index].0 != images[image].0);
                }
            }
        }
        for (image, page, len) in asked {
            let (process, _, base) = images[image];
            let at = base + page * PAGE;
            let end = at + len;
            let wanted = if listed.contains(&image) {
                let head = model.contains(&(image, page));
                let run = (page..PAGES).take_while(|next| model.contains(&(image, *next)) == head).count();
                (head, end.min(at + u32::try_from(run).unwrap() * PAGE))
            } else {
                (false, end)
            };
            prop_assert_eq!(copies.unwritten_run(process, &(at..end)), wanted);
        }
    }

    /// 見せる権限は、書ける実行の権限なら PAGE_EXECUTE_WRITECOPY、書けるだけなら PAGE_WRITECOPY。
    #[test]
    fn only_executable_pages_show_the_executable_copy(executable in any::<bool>()) {
        let (prot, shown) = if executable { (Prot::READ_WRITE_EXECUTE, 0x80) } else { (Prot::READ_WRITE, 0x08) };
        prop_assert_eq!(copy_protect(prot), shown);
    }
}
