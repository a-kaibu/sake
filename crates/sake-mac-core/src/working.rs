//! `getcwd` の入れ物の決まり (macOS 26 Intel、kikizake の組 dynamic)。

/// 大きさが 0 の入れ物 (`EINVAL`)。
pub const INVALID: u8 = 22;
/// 名前が入りきらない (`ERANGE`)。
pub const RANGE: u8 = 34;
/// `getcwd(NULL, 0)` が確保する長さ (`PATH_MAX`)。
pub const LONGEST: u64 = 1024;

/// 名前を書く先。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Room {
    /// 呼ぶ側の入れ物。
    Given(u64),
    /// この長さを確保する。
    Made(u64),
}

/// `getcwd(buffer, size)` の入れ物。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// 呼ぶ側の入れ物 (NULL は 0)。
    pub buffer: u64,
    /// その長さ。
    pub size: u64,
}

/// 終わりの 0 を含めて `needed` バイトの名前を書く先。
///
/// # 契約
/// - 後: 名前が入る所、または errno。NULL に長さを添える形は確かめていないので `None` @test(a_name_never_overruns_its_room)
#[must_use]
pub const fn room(Asked { buffer, size }: Asked, needed: u64) -> Option<Result<Room, u8>> {
    match (buffer, size) {
        (0, 0) => {
            if needed > LONGEST {
                None
            } else {
                Some(Ok(Room::Made(LONGEST)))
            }
        }
        (0, _) => None,
        (_, 0) => Some(Err(INVALID)),
        _ => {
            if needed > size {
                Some(Err(RANGE))
            } else {
                Some(Ok(Room::Given(buffer)))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Asked, INVALID, LONGEST, RANGE, Room, room};

    proptest! {
        #[test]
        fn a_name_never_overruns_its_room(buffer in 0..3_u64, size in 0..2000_u64, needed in 2..2000_u64) {
            let answer = room(Asked { buffer, size }, needed);
            let expected = match (buffer, size) {
                (0, 0) => (needed <= LONGEST).then_some(Ok(Room::Made(LONGEST))),
                (0, _) => None,
                (_, 0) => Some(Err(INVALID)),
                _ => Some(if needed <= size { Ok(Room::Given(buffer)) } else { Err(RANGE) }),
            };
            prop_assert_eq!(answer, expected);
        }
    }
}
