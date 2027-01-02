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
        if unbuilt(arguments, &wanted) {
            return Ok(wanted);
        }
        assert_eq!(shape(self.sake(Reference, identity, arguments, input)?), wanted, "参照実行器 {arguments:?}");
        assert_eq!(shape(self.sake(jit()?, identity, arguments, input)?), wanted, "翻訳した実行器 {arguments:?}");
        Ok(wanted)
    }
}

/// 本物のカーネルが、場面の使う機能を持たずに組まれているか。比べる相手が無いので、その場面は照合しない。
/// 名前を付ける `PR_SET_VMA` は `CONFIG_ANON_VMA_NAME` で組んだカーネルだけにある (CI の Ubuntu にはある)。保護の鍵を配れる CPU
/// (`PKU`) の機械は、鍵の無い sake と比べられない。
pub(super) fn unbuilt(arguments: &[&str], real: &Seen) -> bool {
    (arguments == ["memory_names"] && real.out.starts_with("whole -22\n")) || (arguments == ["protection_keys"] && !real.out.starts_with("alloc -28\n"))
}
