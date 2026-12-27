//! 流れの位置と長さの性質。

use proptest::prelude::*;

use super::{Cursor, Grown, Seek, grown};

/// 流れへの一つの操作。
#[derive(Clone, Debug)]
enum Step {
    Read(u32),
    Write(Vec<u8>),
    Seek(u32),
}

fn step() -> impl Strategy<Value = Step> {
    prop_oneof![(0u32..40).prop_map(Step::Read), prop::collection::vec(any::<u8>(), 0..20).prop_map(Step::Write), (0u32..60).prop_map(Step::Seek)]
}

proptest! {
    /// 読む・書く・動かすをどの順で呼んでも、バイトの列と位置だけの素朴なファイルと同じ数を読み、同じ位置と長さになる。
    #[test]
    fn a_stream_is_a_growing_file(steps in prop::collection::vec(step(), 0..30), block in any::<u32>()) {
        let (mut file, mut at) = (Vec::<u8>::new(), 0usize);
        let mut cursor = Cursor { position: 0, length: 0 };
        for step in steps {
            match step {
                Step::Read(count) => {
                    let got = file.get(at..).map_or(0, |rest| rest.iter().take(usize::try_from(count).expect("小さい数")).count());
                    prop_assert_eq!(usize::try_from(cursor.readable(count)).ok(), Some(got));
                    cursor = cursor.read(count);
                    at = at.saturating_add(got);
                }
                Step::Write(bytes) => {
                    cursor = cursor.written(u32::try_from(bytes.len()).expect("小さい数")).expect("小さい位置");
                    let end = at.saturating_add(bytes.len());
                    if !bytes.is_empty() {
                        file.resize(file.len().max(end), 0);
                        file.splice(at..end, bytes);
                    }
                    at = end;
                }
                Step::Seek(to) => {
                    cursor.position = cursor.sought(Seek { by: to, origin: 0 }).expect("小さい位置");
                    at = usize::try_from(to).expect("小さい位置");
                }
            }
            prop_assert_eq!((usize::try_from(cursor.position).ok(), usize::try_from(cursor.length).ok()), (Some(at), Some(file.len())));
            prop_assert_eq!(cursor.place(block).wrapping_sub(block), cursor.position);
        }
    }

    /// 入る長さでは取り替えず、入らなければ要る長さ以上で、2 倍までなら 2 倍を取る。
    #[test]
    fn a_block_doubles_until_it_fits(capacity in any::<u32>(), length in any::<u32>()) {
        match grown(Grown { capacity, length }) {
            None => prop_assert!(length <= capacity),
            Some(size) => {
                let double = u64::from(capacity).saturating_mul(2);
                prop_assert!(length > capacity && size >= length);
                prop_assert_eq!(u64::from(size), double.min(u64::from(u32::MAX)).max(u64::from(length)));
            }
        }
    }
}
