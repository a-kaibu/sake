//! 書庫を値で組み立て、ゲストのメモリと関数の代わりを持つ相手に手順を走らせる。どの呼び出しを失敗させても、開いたものは閉じる。

use proptest::prelude::*;
use sake_ordered::BTreeMap;

use super::{Act, Buffers, Call, DECRYPT, Fault, Job, NOTE, Order, Refusal, Reply, SCRATCH};
use crate::block::checksum;

/// HFDI のブロックの番地。
const BLOCK: u32 = 0x100;
/// pfnalloc が返し始める番地。
const HEAP: u32 = 0x1000;
const MEMORY: usize = 0x40_0000;

/// 一つのまとまり: 圧縮の種類 (0 は無圧縮、1 は MSZIP の格納ブロック) と、ブロックごとの中身。
#[derive(Clone, Debug)]
struct Folder {
    zip: bool,
    blocks: Vec<Vec<u8>>,
}

impl Folder {
    fn plain(&self) -> Vec<u8> {
        self.blocks.concat()
    }
}

/// 一つのファイル: まとまりと、その中の範囲。
#[derive(Clone, Debug)]
struct File {
    folder: usize,
    offset: usize,
    size: usize,
}

/// 書庫の形。
#[derive(Clone, Debug)]
struct Plan {
    folders: Vec<Folder>,
    files: Vec<File>,
    reserve: [u8; 3],
}

impl Plan {
    fn name(index: usize) -> Vec<u8> {
        format!("f{index}").into_bytes()
    }

    fn bytes(&self) -> Vec<u8> {
        let [header_reserve, folder_reserve, data_reserve] = self.reserve;
        let reserved = self.reserve != [0; 3];
        let mut out = b"MSCF".to_vec();
        out.resize(24, 0);
        out.extend([3, 1]);
        out.extend(u16::try_from(self.folders.len()).expect("数").to_le_bytes());
        out.extend(u16::try_from(self.files.len()).expect("数").to_le_bytes());
        out.extend(u16::from(if reserved { 4_u8 } else { 0 }).to_le_bytes());
        out.extend([0x34, 0x12, 0, 0]);
        if reserved {
            out.extend(u16::from(header_reserve).to_le_bytes());
            out.extend([folder_reserve, data_reserve]);
            out.extend(vec![0xee; usize::from(header_reserve)]);
        }
        let folder_at = out.len();
        for folder in &self.folders {
            out.extend([0; 4]);
            out.extend(u16::try_from(folder.blocks.len()).expect("数").to_le_bytes());
            out.extend(u16::from(folder.zip).to_le_bytes());
            out.extend(vec![0xee; usize::from(folder_reserve)]);
        }
        let table = u32::try_from(out.len()).expect("位置").to_le_bytes();
        out[16..20].copy_from_slice(&table);
        for (index, file) in self.files.iter().enumerate() {
            out.extend(u32::try_from(file.size).expect("大きさ").to_le_bytes());
            out.extend(u32::try_from(file.offset).expect("位置").to_le_bytes());
            out.extend(u16::try_from(file.folder).expect("番号").to_le_bytes());
            out.extend([0; 6]);
            out.extend(Self::name(index));
            out.push(0);
        }
        for (index, folder) in self.folders.iter().enumerate() {
            let at = index.wrapping_mul(usize::from(folder_reserve).wrapping_add(8)).wrapping_add(folder_at);
            let start = u32::try_from(out.len()).expect("位置").to_le_bytes();
            out[at..][..4].copy_from_slice(&start);
            for plain in &folder.blocks {
                let size = u16::try_from(plain.len()).expect("大きさ");
                let data = if folder.zip { [b"CK\x01".as_slice(), &size.to_le_bytes(), &(!size).to_le_bytes(), plain].concat() } else { plain.clone() };
                let mut covered = u16::try_from(data.len()).expect("大きさ").to_le_bytes().to_vec();
                covered.extend(size.to_le_bytes());
                covered.extend(vec![0xee; usize::from(data_reserve)]);
                out.extend(checksum(&covered, checksum(&data, 0)).to_le_bytes());
                out.extend(covered);
                out.extend(data);
            }
        }
        out
    }
}

/// 一つのまとまりを、`split` 番目のブロックの途中で二つの書庫に分けた組。ファイルはまとまりを前から順に区切る。
#[derive(Clone, Debug)]
struct Set {
    folder: Folder,
    /// ファイルの大きさ (前から)。
    sizes: Vec<usize>,
    split: usize,
    cut: prop::sample::Index,
}

impl Set {
    /// (初めの書庫にあるファイルの範囲, 二つの書庫)。
    fn build(&self) -> (Vec<(usize, usize)>, [Vec<u8>; 2]) {
        let plain = self.folder.plain();
        let before: usize = self.folder.blocks[..self.split].iter().map(Vec::len).sum();
        let after = before.wrapping_add(self.folder.blocks[self.split].len());
        let mut ranges = Vec::new();
        let mut offset = 0;
        for &size in &self.sizes {
            let size = size.min(plain.len().wrapping_sub(offset));
            if size > 0 {
                ranges.push((offset, size));
            }
            offset = offset.wrapping_add(size);
        }
        let blocks: Vec<(Vec<u8>, u16)> = self
            .folder
            .blocks
            .iter()
            .map(|plain| {
                let size = u16::try_from(plain.len()).expect("大きさ");
                let data = if self.folder.zip { [b"CK\x01".as_slice(), &size.to_le_bytes(), &(!size).to_le_bytes(), plain].concat() } else { plain.clone() };
                (data, size)
            })
            .collect();
        let (data, size) = &blocks[self.split];
        let cut = 1_usize.wrapping_add(self.cut.index(data.len()));
        let cut = cut.min(data.len());
        let mut first = blocks[..self.split].to_vec();
        first.push((data[..cut].to_vec(), 0));
        let mut second = vec![(data[cut..].to_vec(), *size)];
        second.extend_from_slice(&blocks[self.split.wrapping_add(1)..]);
        let mine: Vec<(usize, usize)> = ranges.iter().copied().filter(|&(offset, _)| offset < after).collect();
        let listed = |continued: u16, only_continued: bool| -> Vec<(usize, usize, usize, u16)> {
            ranges
                .iter()
                .enumerate()
                .filter_map(|(index, &(offset, size))| {
                    let spans = offset < after && offset.wrapping_add(size) > before;
                    match (spans, offset < after) {
                        (true, _) => Some((index, offset, size, continued)),
                        (false, true) => (!only_continued).then_some((index, offset, size, 0)),
                        (false, false) => only_continued.then_some((index, offset, size, 0)),
                    }
                })
                .collect()
        };
        let zip = self.folder.zip;
        let one = cabinet(2, b"b.cab\0d\0", 0, zip, &first, &listed(0xfffe, false));
        let two = cabinet(1, b"a.cab\0d\0", 1, zip, &second, &listed(0xfffd, true));
        (mine, [one, two])
    }
}

/// まとまりが一つの書庫。`files` は (番号, 位置, 大きさ, まとまりの欄)。
fn cabinet(flags: u16, other: &[u8], index: u16, zip: bool, blocks: &[(Vec<u8>, u16)], files: &[(usize, usize, usize, u16)]) -> Vec<u8> {
    let mut out = b"MSCF".to_vec();
    out.resize(24, 0);
    out.extend([3, 1, 1, 0]);
    out.extend(u16::try_from(files.len()).expect("数").to_le_bytes());
    out.extend(flags.to_le_bytes());
    out.extend([0x34, 0x12]);
    out.extend(index.to_le_bytes());
    out.extend(other);
    let folder_at = out.len();
    out.extend([0; 4]);
    out.extend(u16::try_from(blocks.len()).expect("数").to_le_bytes());
    out.extend(u16::from(zip).to_le_bytes());
    let table = u32::try_from(out.len()).expect("位置").to_le_bytes();
    out[16..20].copy_from_slice(&table);
    for &(index, offset, size, folder) in files {
        out.extend(u32::try_from(size).expect("大きさ").to_le_bytes());
        out.extend(u32::try_from(offset).expect("位置").to_le_bytes());
        out.extend(folder.to_le_bytes());
        out.extend([0; 6]);
        out.extend(Plan::name(index));
        out.push(0);
    }
    let start = u32::try_from(out.len()).expect("位置").to_le_bytes();
    out[folder_at..][..4].copy_from_slice(&start);
    for (data, size) in blocks {
        let mut covered = u16::try_from(data.len()).expect("大きさ").to_le_bytes().to_vec();
        covered.extend(size.to_le_bytes());
        out.extend(checksum(&covered, checksum(data, 0)).to_le_bytes());
        out.extend(covered);
        out.extend(data);
    }
    out
}

fn set() -> impl Strategy<Value = Set> {
    let block = proptest::collection::vec(any::<u8>(), 1..40);
    (any::<bool>(), proptest::collection::vec(block, 1..4), proptest::collection::vec(1usize..50, 1..5), any::<prop::sample::Index>(), any::<prop::sample::Index>())
        .prop_map(|(zip, blocks, sizes, split, cut)| {
            let split = split.index(blocks.len());
            Set { folder: Folder { zip, blocks }, sizes, split, cut }
        })
}

/// 一度の呼び出しで失敗を差し込むときの答え方。
#[derive(Clone, Copy, Debug)]
enum Spoil {
    /// -1。
    Negative,
    /// 0。
    Zero,
    /// 本来より 1 少ない数。
    Short,
}

/// ゲストの代わり。
struct Host {
    memory: Vec<u8>,
    /// 開く名前ごとの書庫。初めのものは名前を問わない。
    images: Vec<(Vec<u8>, Vec<u8>)>,
    /// 開いている書庫の中身。
    opened: BTreeMap<u32, usize>,
    heap: u32,
    /// 開いている書庫と、その位置。
    open: BTreeMap<u32, usize>,
    next_file: u32,
    /// 書き先ごとの (ファイルの番号, 書かれたバイト)。
    targets: BTreeMap<u32, (usize, Vec<u8>)>,
    done: Vec<(usize, Vec<u8>)>,
    closed_targets: Vec<u32>,
    copies: usize,
    calls: usize,
    /// 失敗させた呼び出し。
    spoiled: Option<Call>,
}

impl Host {
    fn new(image: Vec<u8>) -> Self {
        Self { memory: vec![0; MEMORY], images: vec![(Vec::new(), image)], opened: BTreeMap::new(), heap: HEAP, open: BTreeMap::new(), next_file: 5, targets: BTreeMap::new(), done: Vec::new(), closed_targets: Vec::new(), copies: 0, calls: 0, spoiled: None }
    }

    fn span(&mut self, at: u32, len: u32) -> &mut [u8] {
        let at = usize::try_from(at).expect("番地");
        &mut self.memory[at..][..usize::try_from(len).expect("長さ")]
    }

    fn word(&mut self, at: u32) -> u32 {
        u32::from_le_bytes(self.span(at, 4).try_into().expect("4 バイト"))
    }

    fn position(&self, file: u32) -> usize {
        self.open.get(&file).copied().expect("開いた書庫")
    }

    fn perform(&mut self, call: Call) -> u32 {
        match call {
            Call::Open => {
                let file = self.next_file;
                self.next_file = self.next_file.wrapping_add(1);
                let name: Vec<u8> = self.span(BLOCK + SCRATCH, 0x100).iter().copied().take_while(|&byte| byte != 0).collect();
                let which = self.images.iter().position(|(wanted, _)| !wanted.is_empty() && name.ends_with(wanted)).unwrap_or(0);
                self.opened.insert(file, which);
                self.open.insert(file, 0);
                file
            }
            Call::Read { file, at, len } => {
                let position = self.position(file);
                let which = self.opened.get(&file).copied().expect("開いた書庫");
                let got: Vec<u8> = self.images[which].1.iter().skip(position).take(usize::try_from(len).expect("長さ")).copied().collect();
                self.open.insert(file, position.wrapping_add(got.len()));
                let count = u32::try_from(got.len()).expect("長さ");
                self.span(at, count).copy_from_slice(&got);
                count
            }
            Call::Write { file, at, len } => {
                let bytes = self.span(at, len).to_vec();
                self.targets.get_mut(&file).expect("開いた書き先").1.extend(bytes);
                len
            }
            Call::Close { file } => {
                if self.open.remove(&file).is_none() {
                    assert!(self.targets.remove(&file).is_some(), "開いていないものを閉じた");
                    self.closed_targets.push(file);
                }
                0
            }
            Call::Seek { file, offset, origin } => {
                let offset = usize::try_from(offset).expect("位置");
                let position = if origin == 0 { offset } else { self.position(file).wrapping_add(offset) };
                self.open.insert(file, position);
                u32::try_from(position).expect("位置")
            }
            Call::Alloc { size } => {
                let at = self.heap;
                self.heap = self.heap.wrapping_add(size.next_multiple_of(16));
                at
            }
            Call::Free { .. } => 0,
            Call::Notify { kind: 2 } => {
                let index = self.copies;
                self.copies = self.copies.wrapping_add(1);
                let target = u32::try_from(index).expect("番号").wrapping_add(1000);
                self.targets.insert(target, (index, Vec::new()));
                target
            }
            Call::Notify { kind: 3 } => {
                let target = self.word(BLOCK + NOTE + 20);
                let finished = self.targets.remove(&target).expect("開いた書き先");
                self.done.push(finished);
                1
            }
            Call::Notify { .. } | Call::Decrypt => 1,
        }
    }

    /// 手順を終わりまで進める。`spoil` 番目の呼び出しは失敗させる。
    fn run(&mut self, buffers: &mut Buffers, decrypt: bool, spoil: Option<(usize, Spoil)>) -> Result<Option<(Fault, u32)>, Refusal> {
        let mut job = Job::new(Order { block: BLOCK, open: b"c:\\a.cab".to_vec(), path: 0x80, user: 0x55, decrypt, folder_path: b"c:\\".to_vec() });
        let mut value = 0;
        let mut loaded = Vec::new();
        for _ in 0..100_000 {
            let act = job.resume(buffers, Reply { value, loaded: &loaded });
            let (stores, call, loads) = match act {
                Act::Call { stores, call, loads } => (stores, call, loads),
                Act::Done { fault } => return Ok(fault),
                Act::Refused(refusal) => return Err(refusal),
            };
            for store in stores {
                let len = u32::try_from(store.bytes.len()).expect("長さ");
                self.span(store.at, len).copy_from_slice(&store.bytes);
            }
            let spoiled = spoil.filter(|&(at, _)| at == self.calls).map(|(_, how)| how);
            self.calls = self.calls.wrapping_add(1);
            if spoiled.is_some() {
                self.spoiled = Some(call);
            }
            value = match (spoiled, call) {
                // 閉じると返すは戻り値を使わないので、いつも行う。
                (None, _) | (Some(_), Call::Close { .. } | Call::Free { .. }) => self.perform(call),
                (Some(Spoil::Short), Call::Read { .. } | Call::Write { .. }) => self.perform(call).saturating_sub(1),
                // 置き場の失敗は NULL、開く失敗は -1 だけ。
                (Some(Spoil::Zero), call) if !matches!(call, Call::Open) => 0,
                (Some(_), Call::Alloc { .. }) => 0,
                (Some(_), _) => u32::MAX,
            };
            loaded = loads.iter().map(|load| self.span(load.at, load.len).to_vec()).collect();
        }
        panic!("終わらない");
    }
}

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
