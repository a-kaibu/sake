use proptest::prelude::*;

use super::{Plan, Reader, Seek};
use crate::stdio::BLOCK;

/// 記述子の代わり: ファイルの中身と位置。
struct File {
    bytes: Vec<u8>,
    offset: usize,
}

impl File {
    fn block(&mut self) -> Vec<u8> {
        let rest = self.bytes.get(self.offset..).unwrap_or_default();
        let block = rest.get(..BLOCK).unwrap_or(rest).to_vec();
        self.offset = self.offset.saturating_add(block.len());
        block
    }

    fn read(&mut self, reader: &mut Reader, wanted: usize) -> Vec<u8> {
        let mut out = Vec::new();
        while out.len() < wanted {
            if reader.ahead().is_empty() {
                let block = self.block();
                if block.is_empty() {
                    break;
                }
                reader.filled(block);
            }
            out.extend_from_slice(reader.take(wanted.saturating_sub(out.len())));
        }
        out
    }

    fn seek(&mut self, reader: &mut Reader, target: usize) {
        match reader.seek(Seek { target: u64::try_from(target).unwrap(), offset: u64::try_from(self.offset).unwrap() }) {
            Plan::Within => {}
            Plan::Move(at) => self.offset = usize::try_from(at).unwrap(),
            Plan::Refill { at, skip } => {
                self.offset = usize::try_from(at).unwrap();
                let block = self.block();
                if !reader.realigned(block, skip) {
                    self.offset = target;
                }
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Step {
    Read(usize),
    Seek(usize),
    /// `ungetc`。
    Back(u8),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![
        3 => (0..2 * BLOCK).prop_map(Step::Read),
        1 => (0..4_usize).prop_map(Step::Read),
        2 => (0..4 * BLOCK).prop_map(Step::Seek),
        2 => any::<u8>().prop_map(Step::Back),
    ]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 戻したバイトは戻した逆の順に読み、読み切るまで `has_put_back` が真。
    #[test]
    fn put_back_bytes_come_first(bytes in proptest::collection::vec(any::<u8>(), 0..8)) {
        let mut reader = Reader::default();
        reader.filled(b"abc".to_vec());
        for byte in &bytes {
            reader.put_back(*byte);
        }
        prop_assert_eq!(reader.has_put_back(), !bytes.is_empty());
        prop_assert_eq!(reader.waiting(), bytes.len().saturating_add(3));
        let back: Vec<u8> = bytes.iter().rev().copied().collect();
        if !bytes.is_empty() {
            prop_assert_eq!(reader.take(8), &back[..]);
        }
        prop_assert!(!reader.has_put_back());
        prop_assert_eq!(reader.take(8), b"abc");
    }

    /// 読みと `ungetc` と `fseek` のどんな並びでも、戻したバイト (後のものから) と、位置からのファイルの中身が順に返る。
    #[test]
    fn a_reader_returns_the_file_in_order(
        length in 0..3 * BLOCK,
        steps in proptest::collection::vec(step(), 0..16),
    ) {
        let bytes: Vec<u8> = (0..length).map(|at| at.to_le_bytes()[0]).collect();
        let mut file = File { bytes: bytes.clone(), offset: 0 };
        let mut reader = Reader::default();
        let mut position = 0_usize;
        let mut pushed: Vec<u8> = Vec::new();
        for step in steps {
            match step {
                Step::Read(wanted) => {
                    let got = file.read(&mut reader, wanted);
                    let rest = bytes.get(position..).unwrap_or_default();
                    let expected: Vec<u8> = pushed.iter().rev().chain(rest).take(wanted).copied().collect();
                    prop_assert_eq!(&got, &expected);
                    position = position.saturating_add(got.len().saturating_sub(pushed.len()));
                    pushed.truncate(pushed.len().saturating_sub(got.len()));
                }
                Step::Seek(target) => {
                    file.seek(&mut reader, target);
                    position = target;
                    pushed.clear();
                }
                Step::Back(byte) => {
                    reader.put_back(byte);
                    pushed.push(byte);
                }
            }
            // 記述子は、入れ物に残る分だけ先にいる。
            prop_assert_eq!(file.offset.saturating_add(pushed.len()), position.saturating_add(reader.waiting()));
        }
    }
}

/// 戻したバイトは、ブロックの残りより先に読み、`fseek` で捨てる。
#[test]
fn a_byte_put_back_is_read_first() {
    let mut reader = Reader::default();
    reader.filled(b"abc".to_vec());
    assert_eq!(reader.take(1), b"a");
    reader.put_back(b'x');
    reader.put_back(b'y');
    assert_eq!(reader.waiting(), 4);
    assert_eq!(reader.take(1), b"y");
    assert_eq!(reader.take(9), b"x");
    assert_eq!(reader.take(9), b"bc");
    reader.put_back(b'z');
    assert_eq!(reader.seek(Seek { target: 1, offset: 3 }), Plan::Within);
    assert_eq!(reader.take(9), b"bc");
}
