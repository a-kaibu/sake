//! 書庫を値で組み立て、ゲストのメモリと関数の代わりを持つ相手に手順を走らせる。どの呼び出しを失敗させても、開いたものは閉じる。

use proptest::prelude::*;

use super::{Buffers, Call, DECRYPT, Fault, NOTE, SCRATCH};

mod model;
use model::{Folder, File, Plan, set};

mod host;
use host::{Spoil, Host};

/// HFDI のブロックの番地。
const BLOCK: u32 = 0x100;
/// pfnalloc が返し始める番地。
const HEAP: u32 = 0x1000;
const MEMORY: usize = 0x40_0000;

fn folder() -> impl Strategy<Value = Folder> {
    let block = proptest::collection::vec(any::<u8>(), 1..40);
    (any::<bool>(), proptest::collection::vec(block, 1..4)).prop_map(|(zip, blocks)| Folder { zip, blocks })
}

fn plan() -> impl Strategy<Value = Plan> {
    let reserve = prop_oneof![Just([0; 3]), (0u8..6, 0u8..4, 0u8..4).prop_map(|(a, b, c)| [a, b, c])];
    (proptest::collection::vec(folder(), 1..3), proptest::collection::vec((any::<prop::sample::Index>(), any::<prop::sample::Index>(), any::<prop::sample::Index>()), 0..4), reserve).prop_map(|(folders, picks, reserve)| {
        let files = picks
            .into_iter()
            .map(|(folder, start, end)| {
                let folder = folder.index(folders.len());
                let len = folders[folder].plain().len();
                let offset = start.index(len);
                let size = end.index(len.wrapping_sub(offset).wrapping_add(1));
                File { folder, offset, size }
            })
            .collect();
        Plan { folders, files, reserve }
    })
}

fn spoil() -> impl Strategy<Value = (usize, Spoil)> {
    (0usize..80, prop_oneof![Just(Spoil::Negative), Just(Spoil::Zero), Just(Spoil::Short)])
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どのファイルも、まとまりの中身のその範囲が書かれる。同じ HFDI で二度目も同じ。
    #[test]
    fn every_file_gets_its_range(plan in plan(), decrypt in any::<bool>()) {
        let mut buffers = Buffers::default();
        let mut host = Host::new(plan.bytes());
        for _ in 0..2 {
            host.copies = 0;
            host.done.clear();
            prop_assert_eq!(host.run(&mut buffers, decrypt, None), Ok(None));
            prop_assert!(host.open.is_empty() && host.targets.is_empty());
            let want: Vec<(usize, Vec<u8>)> = plan.files.iter().enumerate().map(|(index, file)| (index, plan.folders[file.folder].plain()[file.offset..][..file.size].to_vec())).collect();
            prop_assert_eq!(&host.done, &want);
        }
    }

    /// どの呼び出しが失敗しても、終わり、開いた書庫と書き先は閉じる。
    #[test]
    fn every_failure_closes_what_was_opened(plan in plan(), decrypt in any::<bool>(), spoil in spoil()) {
        let mut buffers = Buffers::default();
        let mut host = Host::new(plan.bytes());
        // 位置を偽ると別のバイトをまとまりとして読み、扱わない書庫と答えうる。そのときは呼び出しを止めて終わる。
        let outcome = host.run(&mut buffers, decrypt, Some(spoil));
        let expected = match (host.spoiled, spoil.1) {
            (Some(Call::Write { .. }), _) | (Some(Call::Notify { kind: 3 }), Spoil::Zero) => Some(Fault::Target),
            (Some(Call::Alloc { .. }), _) => Some(Fault::Alloc),
            (Some(Call::Open), _) => Some(Fault::NotFound),
            (Some(Call::Notify { .. } | Call::Decrypt), Spoil::Negative | Spoil::Short) => Some(Fault::Abort),
            _ => None,
        };
        if let Some(fault) = expected {
            prop_assert_eq!(outcome, Ok(Some((fault, 0))));
        }
        if outcome.is_ok() {
            prop_assert!(host.open.is_empty(), "{:?}", host.open);
            // 閉じると知らせに -1 や 0 が返ったときは、書き先は知らせを受けた側のもの。
            prop_assert!(host.targets.len() <= 1);
        }
    }

    /// 二つの書庫に分けた組でも、初めの書庫にあるファイルはその範囲が書かれる。
    #[test]
    fn a_split_set_gives_every_file_its_range(set in set(), decrypt in any::<bool>(), spoil in proptest::option::of(spoil())) {
        let (ranges, [one, two]) = set.build();
        let mut host = Host::new(one);
        host.images.push((b"b.cab".to_vec(), two));
        let outcome = host.run(&mut Buffers::default(), decrypt, spoil);
        if spoil.is_none() {
            prop_assert_eq!(outcome, Ok(None));
            prop_assert!(host.open.is_empty() && host.targets.is_empty());
            let plain = set.folder.plain();
            let want: Vec<(usize, Vec<u8>)> = ranges.iter().enumerate().map(|(index, &(offset, size))| (index, plain[offset..][..size].to_vec())).collect();
            prop_assert_eq!(&host.done, &want);
        } else if outcome.is_ok() {
            prop_assert!(host.open.is_empty());
        }
    }

    /// 途中で切れた書庫は、失敗を答えるか全てのファイルを書き、開いたものは閉じる。
    #[test]
    fn a_cut_cabinet_ends(plan in plan(), cut in any::<prop::sample::Index>()) {
        let mut image = plan.bytes();
        image.truncate(cut.index(image.len()));
        let mut host = Host::new(image);
        let outcome = host.run(&mut Buffers::default(), false, None);
        prop_assert!(host.open.is_empty() && host.targets.is_empty());
        if outcome == Ok(None) {
            prop_assert_eq!(host.done.len(), plan.files.len());
        }
    }

    /// 壊したバイトがあっても落ちずに終わる。
    #[test]
    fn a_damaged_cabinet_ends(plan in plan(), damage in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..4)) {
        let mut image = plan.bytes();
        for (at, byte) in damage {
            let at = at.index(image.len());
            image[at] = byte;
        }
        let mut host = Host::new(image);
        if host.run(&mut Buffers::default(), false, None).is_ok() {
            prop_assert!(host.open.is_empty());
        }
    }
}

/// 復号の知らせの構造体は置き場の中に収まる。
#[test]
fn places_fit_in_the_handle() {
    const { assert!(SCRATCH < NOTE && NOTE.wrapping_add(40) <= DECRYPT && DECRYPT.wrapping_add(30) <= 0x804) };
    assert_eq!(usize::try_from(NOTE).expect("番地") + super::opening::CLEARED.len(), 0x648);
}

proptest! {
    /// 返す置き場は、作業の置き場の後に、0 でないまとまり・ブロック・予備の置き場。
    #[test]
    fn owned_lists_every_live_block(work in proptest::collection::vec(1u32..100, 0..4), folder_at in 0u32..3, data_at in 0u32..3, header_at in 0u32..3) {
        let buffers = Buffers { work: work.clone(), folder_at, data_at, header_at, ..Buffers::default() };
        let mut expected = work;
        expected.extend([folder_at, data_at, header_at].into_iter().filter(|at| *at != 0));
        prop_assert_eq!(buffers.owned(), expected);
    }
}
