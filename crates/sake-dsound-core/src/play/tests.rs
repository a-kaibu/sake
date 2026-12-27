//! 測った組の答え。

use super::{Asked, Buffer, Refusal, looping};

/// guest/dsoundrandom.golden の matrix の旗の順。
const FLAGS: [u32; 14] = [0, 1, 2, 3, 4, 5, 8, 9, 0x10, 0x20, 0x21, 0x40, 0x80, 0x8000_0000];

#[test]
fn matches_the_measured_matrix() {
    let argument = Err(Refusal::InvalidArgument);
    for flags in FLAGS {
        assert_eq!(looping(Buffer::Plain, Asked { reserved: 0, priority: 0, flags }), if flags <= 1 { Ok(flags == 1) } else { argument });
        assert_eq!(looping(Buffer::Primary, Asked { reserved: 0, priority: 0, flags }), if flags == 1 { Ok(true) } else { argument });
        let deferred = match flags {
            2 | 3 => Err(Refusal::InvalidCall),
            0x40 | 0x80 | 0x8000_0000 => argument,
            _ => Ok(flags & 1 != 0),
        };
        for priority in [0, 1, u32::MAX] {
            assert_eq!(looping(Buffer::Deferred, Asked { reserved: 0, priority, flags }), deferred);
            if priority != 0 {
                assert_eq!(looping(Buffer::Plain, Asked { reserved: 0, priority, flags }), argument);
                assert_eq!(looping(Buffer::Primary, Asked { reserved: 0, priority, flags }), argument);
            }
        }
        assert_eq!(looping(Buffer::Plain, Asked { reserved: 1, priority: 0, flags }), argument);
    }
}
