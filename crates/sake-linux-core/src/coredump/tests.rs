use sake_ordered::BTreeMap;

use proptest::prelude::*;

use super::{CoreFilter, CoreFilters};
use crate::errno::Errno;
use crate::userns::table::Fork;

/// 書き込んだ文字列と、本物の Linux (6.18) の答え。`None` は拒む。
#[test]
fn numbers_are_read_like_kstrtouint() {
    let cases: [(&[u8], Result<u32, Errno>); 18] = [
        (b"0x7f", Ok(0x7f)),
        (b"17", Ok(17)),
        (b"017", Ok(0o17)),
        (b"0xffffffff", Ok(0x1ff)),
        (b"4294967296", Err(Errno::Range)),
        (b"-1", Err(Errno::Invalid)),
        (b"+5", Ok(5)),
        (b" 5", Err(Errno::Invalid)),
        (b"5 ", Err(Errno::Invalid)),
        (b"5\n", Ok(5)),
        (b"5\n\n", Err(Errno::Invalid)),
        (b"0x", Err(Errno::Invalid)),
        (b"08", Err(Errno::Invalid)),
        (b"0X1F", Ok(0x1f)),
        (b"", Err(Errno::Invalid)),
        (b"\n", Err(Errno::Invalid)),
        (b"5\0abc", Ok(5)),
        // (34 バイトより後ろは読まない)
        (b"0000000000000000000000000000000000007", Ok(0)),
    ];
    for (text, wanted) in cases {
        assert_eq!(CoreFilter::written(text).map(CoreFilter::listed), wanted.map(|value| CoreFilter(value).listed()), "{text:?}");
    }
}

proptest! {
    #[test]
    fn a_filter_reads_back_what_was_written(value: u32, hex: bool) {
        let text = if hex { format!("{value:#x}\n") } else { format!("{value}") };
        let filter = CoreFilter::written(text.as_bytes()).unwrap();
        prop_assert_eq!(filter.listed(), format!("{:08x}\n", value % 512).into_bytes());
    }

    #[test]
    fn filters_follow_a_model(steps in prop::collection::vec((0..4_u8, 1..5_u32, 1..5_u32, 0..512_u32), 0..40)) {
        let mut filters = CoreFilters::default();
        // (居ない番号は始めの値、終わった番号は `None`)
        let mut model: BTreeMap<u32, Option<u32>> = BTreeMap::new();
        for (step, one, other, value) in steps {
            match step {
                0 => {
                    let alive = model.get(&one) != Some(&None);
                    prop_assert_eq!(filters.set(one, CoreFilter(value)).is_ok(), alive);
                    if alive {
                        model.insert(one, Some(value));
                    }
                }
                1 => {
                    filters.fork(Fork { parent: one, child: other });
                    let parent = model.get(&one).copied().unwrap_or(Some(0x33));
                    model.insert(other, parent);
                }
                2 => {
                    filters.end(one);
                    model.insert(one, None);
                }
                _ => prop_assert_eq!(filters.of(one), model.get(&one).copied().unwrap_or(Some(0x33)).map(CoreFilter)),
            }
        }
    }
}
