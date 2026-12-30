//! 初めに全て届いている標準入力。

use sake_num::{Absent, OrAbsent as _};

/// 初めに全て届いている標準入力。まだ読んでいない残りを覚える。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stdin {
    bytes: Vec<u8>,
    at: usize,
}

impl Stdin {
    /// `bytes` の始めから読む標準入力。
    ///
    /// # 契約
    /// - 後: 残りは `bytes` の全て @test(what_is_consumed_and_what_is_left_make_the_whole_input)
    #[must_use]
    pub const fn new(bytes: Vec<u8>) -> Stdin {
        Stdin { bytes, at: 0 }
    }

    /// まだ読んでいない残り。
    ///
    /// # 契約
    /// - 後: 読み終えたバイトの後ろの全て。全て読んだなら空 @test(what_is_consumed_and_what_is_left_make_the_whole_input)
    #[must_use]
    pub fn rest(&self) -> &[u8] {
        self.bytes.get(self.at..).absent(Absent::PastEnd, &[])
    }

    /// 残りの初めの `count` バイトを読み終える。
    ///
    /// # 契約
    /// - 後: 残りから初めの `count` バイトが消える。残りより多ければ空になる @test(what_is_consumed_and_what_is_left_make_the_whole_input)
    #[flux_rs::spec(fn(&mut Self, usize) -> ())]
    pub const fn consume(&mut self, count: usize) {
        self.at = self.at.saturating_add(count);
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    proptest! {
        #[test]
        fn what_is_consumed_and_what_is_left_make_the_whole_input(bytes in proptest::collection::vec(any::<u8>(), 0..64), reads in proptest::collection::vec(prop_oneof![0usize..20, Just(usize::MAX)], 0..8)) {
            let mut stdin = Stdin::new(bytes.clone());
            let mut left = &bytes[..];
            prop_assert_eq!(stdin.rest(), left);
            for count in reads {
                stdin.consume(count);
                left = &left[count.min(left.len())..];
                prop_assert_eq!(stdin.rest(), left);
            }
        }
    }
}
