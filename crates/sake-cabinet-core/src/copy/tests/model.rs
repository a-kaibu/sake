//! 試験で作るキャビネット。

use proptest::prelude::*;
use crate::block::checksum;

/// 一つのまとまり: 圧縮の種類 (0 は無圧縮、1 は MSZIP の格納ブロック) と、ブロックごとの中身。
#[derive(Clone, Debug)]
pub(super) struct Folder {
    pub(super) zip: bool,
    pub(super) blocks: Vec<Vec<u8>>,
}

impl Folder {
    pub(super) fn plain(&self) -> Vec<u8> {
        self.blocks.concat()
    }
}

/// 一つのファイル: まとまりと、その中の範囲。
#[derive(Clone, Debug)]
pub(super) struct File {
    pub(super) folder: usize,
    pub(super) offset: usize,
    pub(super) size: usize,
}

/// 書庫の形。
#[derive(Clone, Debug)]
pub(super) struct Plan {
    pub(super) folders: Vec<Folder>,
    pub(super) files: Vec<File>,
    pub(super) reserve: [u8; 3],
}

impl Plan {
    pub(super) fn name(index: usize) -> Vec<u8> {
        format!("f{index}").into_bytes()
    }

    pub(super) fn bytes(&self) -> Vec<u8> {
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
pub(super) struct Set {
    pub(super) folder: Folder,
    /// ファイルの大きさ (前から)。
    pub(super) sizes: Vec<usize>,
    pub(super) split: usize,
    pub(super) cut: prop::sample::Index,
}

impl Set {
    /// (初めの書庫にあるファイルの範囲, 二つの書庫)。
    pub(super) fn build(&self) -> (Vec<(usize, usize)>, [Vec<u8>; 2]) {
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
pub(super) fn cabinet(flags: u16, other: &[u8], index: u16, zip: bool, blocks: &[(Vec<u8>, u16)], files: &[(usize, usize, usize, u16)]) -> Vec<u8> {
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

pub(super) fn set() -> impl Strategy<Value = Set> {
    let block = proptest::collection::vec(any::<u8>(), 1..40);
    (any::<bool>(), proptest::collection::vec(block, 1..4), proptest::collection::vec(1usize..50, 1..5), any::<prop::sample::Index>(), any::<prop::sample::Index>())
        .prop_map(|(zip, blocks, sizes, split, cut)| {
            let split = split.index(blocks.len());
            Set { folder: Folder { zip, blocks }, sizes, split, cut }
        })
}
