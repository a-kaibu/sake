//! 呼び出しに答える試験の相手。

use sake_ordered::BTreeMap;
use sake_winapi::word::Word;
use crate::copy::{Act, Buffers, Call, Fault, Job, NOTE, Order, Refusal, Reply, SCRATCH};
use super::{BLOCK, HEAP, MEMORY};

/// 一度の呼び出しで失敗を差し込むときの答え方。
#[derive(Clone, Copy, Debug)]
pub(super) enum Spoil {
    /// -1。
    Negative,
    /// 0。
    Zero,
    /// 本来より 1 少ない数。
    Short,
}

/// ゲストの代わり。
pub(super) struct Host {
    pub(super) memory: Vec<u8>,
    /// 開く名前ごとの書庫。初めのものは名前を問わない。
    pub(super) images: Vec<(Vec<u8>, Vec<u8>)>,
    /// 開いている書庫の中身。
    pub(super) opened: BTreeMap<u32, usize>,
    pub(super) heap: u32,
    /// 開いている書庫と、その位置。
    pub(super) open: BTreeMap<u32, usize>,
    pub(super) next_file: u32,
    /// 書き先ごとの (ファイルの番号, 書かれたバイト)。
    pub(super) targets: BTreeMap<u32, (usize, Vec<u8>)>,
    pub(super) done: Vec<(usize, Vec<u8>)>,
    pub(super) closed_targets: Vec<u32>,
    pub(super) copies: usize,
    pub(super) calls: usize,
    /// 失敗させた呼び出し。
    pub(super) spoiled: Option<Call>,
}

impl Host {
    pub(super) fn new(image: Vec<u8>) -> Self {
        Self { memory: vec![0; MEMORY], images: vec![(Vec::new(), image)], opened: BTreeMap::new(), heap: HEAP, open: BTreeMap::new(), next_file: 5, targets: BTreeMap::new(), done: Vec::new(), closed_targets: Vec::new(), copies: 0, calls: 0, spoiled: None }
    }

    pub(super) fn span(&mut self, at: u32, len: u32) -> &mut [u8] {
        let at = usize::try_from(at).expect("番地");
        &mut self.memory[at..][..usize::try_from(len).expect("長さ")]
    }

    pub(super) fn word(&mut self, at: u32) -> u32 {
        u32::from_le_bytes(self.span(at, 4).try_into().expect("4 バイト"))
    }

    pub(super) fn position(&self, file: u32) -> usize {
        self.open.get(&file).copied().expect("開いた書庫")
    }

    pub(super) fn perform(&mut self, call: Call) -> u32 {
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
    pub(super) fn run(&mut self, buffers: &mut Buffers, decrypt: bool, spoil: Option<(usize, Spoil)>) -> Result<Option<(Fault, u32)>, Refusal> {
        let mut job = Job::new(Order { block: BLOCK, open: b"c:\\a.cab".to_vec(), path: 0x80, user: 0x55, word: Word::Narrow, decrypt, folder_path: b"c:\\".to_vec() });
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
