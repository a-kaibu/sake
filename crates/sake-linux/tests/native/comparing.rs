//! 本物の Linux と sake の実行器の結果を比べる。

use super::*;

impl Placed {
    /// 三つの結果が同じことを確かめ、その結果を返す。
    pub(super) fn compare(&self, arguments: &[&str], input: &[u8]) -> Tried<Seen> {
        self.compare_shaped(arguments, input, |seen| seen)
    }

    /// [`Self::compare`] と同じだが、比べる前に三つの結果を `shape` で整える (機械の CPU で替わる所を外す)。
    pub(super) fn compare_shaped(&self, arguments: &[&str], input: &[u8], shape: impl Fn(Seen) -> Seen) -> Tried<Seen> {
        let (wanted, identity) = self.native(arguments, input)?;
        let wanted = shape(wanted);
        assert_eq!(shape(self.sake(Reference, identity, arguments, input)?), wanted, "参照実行器 {arguments:?}");
        assert_eq!(shape(self.sake(jit()?, identity, arguments, input)?), wanted, "翻訳した実行器 {arguments:?}");
        Ok(wanted)
    }
}
