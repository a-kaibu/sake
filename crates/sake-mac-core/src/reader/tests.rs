use proptest::prelude::*;

use super::{Plan, Reader};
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
        match reader.seek(u64::try_from(target).unwrap(), u64::try_from(self.offset).unwrap()) {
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

    /// 読みと `fseek` のどんな並びでも、位置からのファイルの中身が順に返る。
    #[test]
    fn a_reader_returns_the_file_in_order(
        length in 0..3 * BLOCK,
        steps in proptest::collection::vec(prop_oneof![(0..2 * BLOCK).prop_map(Ok), (0..4 * BLOCK).prop_map(Err)], 0..12),
    ) {
        let bytes: Vec<u8> = (0..length).map(|at| at.to_le_bytes()[0]).collect();
        let mut file = File { bytes: bytes.clone(), offset: 0 };
        let mut reader = Reader::default();
        let mut position = 0_usize;
        for step in steps {
            match step {
                Ok(wanted) => {
                    let got = file.read(&mut reader, wanted);
                    let rest = bytes.get(position..).unwrap_or_default();
                    prop_assert_eq!(&got[..], rest.get(..wanted).unwrap_or(rest));
                    position = position.saturating_add(got.len());
                }
                Err(target) => {
                    file.seek(&mut reader, target);
                    position = target;
                }
            }
            prop_assert_eq!(file.offset.saturating_sub(reader.ahead().len()), position);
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
    assert_eq!(reader.seek(1, 3), Plan::Within);
    assert_eq!(reader.take(9), b"bc");
}
