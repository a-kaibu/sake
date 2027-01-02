//! ホストから借りた内容が、同じ中身をメモリに置いたのと同じに見えること。

use proptest::prelude::*;

use super::*;

/// 一度に返すのは `most` バイトまでのホスト (短い読みも扱えることを確かめる)。
struct Host {
    contents: Vec<Vec<u8>>,
    most: usize,
}

impl Origin for Host {
    fn read(&mut self, key: Key, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        let most = self.most.min(out.len());
        self.contents.read(key, at, &mut out[..most])
    }
}

/// 置き場所への一つの操作。
#[derive(Clone, Debug)]
enum Act {
    Read(u64, usize),
    Write(u64, Vec<u8>),
    Resize(u64),
    Reserve(u64, u64, bool),
    Punch(u64, u64),
}

fn position() -> impl Strategy<Value = u64> {
    0..3 * PAGE
}

fn act() -> impl Strategy<Value = Act> {
    prop_oneof![
        (position(), 0..2 * PAGE_LEN).prop_map(|(at, len)| Act::Read(at, len)),
        (position(), proptest::collection::vec(any::<u8>(), 0..64)).prop_map(|(at, data)| Act::Write(at, data)),
        position().prop_map(Act::Resize),
        (position(), position(), any::<bool>()).prop_map(|(at, end, grow)| Act::Reserve(at, end, grow)),
        (position(), position()).prop_map(|(at, end)| Act::Punch(at, end)),
    ]
}

/// `store` の内容 `file` の、長さと全ての中身。
fn whole<S: Store>(store: &mut S, file: ContentId) -> (u64, Vec<u8>) {
    let size = store.size(file).unwrap();
    let mut bytes = vec![0u8; usize::try_from(size).unwrap()];
    assert_eq!(store.read(file, 0, &mut bytes).unwrap(), bytes.len());
    (size, bytes)
}

proptest! {
    #[test]
    fn lent_contents_match_contents_in_memory(
        contents in proptest::collection::vec(any::<u8>(), 0..2 * PAGE_LEN),
        most in 1..2 * PAGE_LEN,
        acts in proptest::collection::vec(act(), 0..8),
    ) {
        let file = ContentId::new(1);
        let limit = 64 * PAGE;
        let mut lent = Outside::new(limit, Host { contents: vec![contents.clone()], most });
        lent.create(file).unwrap();
        lent.lend(file, Borrowed { key: Key(0), size: len64(contents.len()) }).unwrap();
        let mut kept = InMemory::new(limit);
        kept.create(file).unwrap();
        kept.write(file, 0, &contents).unwrap();
        prop_assert_eq!(whole(&mut lent, file), whole(&mut kept, file));
        for act in acts {
            match act {
                Act::Read(at, len) => {
                    let (mut one, mut other) = (vec![1u8; len], vec![1u8; len]);
                    prop_assert_eq!(lent.read(file, at, &mut one), kept.read(file, at, &mut other));
                    prop_assert_eq!(one, other);
                }
                Act::Write(at, data) => prop_assert_eq!(lent.write(file, at, &data), kept.write(file, at, &data)),
                Act::Resize(size) => prop_assert_eq!(lent.resize(file, size), kept.resize(file, size)),
                Act::Reserve(at, end, grow) => prop_assert_eq!(lent.reserve(file, at..end, grow), kept.reserve(file, at..end, grow)),
                Act::Punch(at, end) => prop_assert_eq!(lent.punch(file, at..end), kept.punch(file, at..end)),
            }
            prop_assert_eq!(whole(&mut lent, file), whole(&mut kept, file));
        }
        prop_assert_eq!(lent.remove(file), Ok(()));
        prop_assert!(lent.size(file).is_err());
    }
}
