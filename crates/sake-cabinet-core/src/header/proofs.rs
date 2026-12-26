//! [`super::probe`] の証明。

use super::{HEADER, Probe, probe};

/// 読めたと答えるのは、36 バイトの "MSCF" で版が 1.3 のものだけ。どの長さでも落ちない。
#[kani::proof]
#[kani::unwind(6)]
fn probe_accepts_only_version_1_3() {
    let bytes: [u8; HEADER + 1] = kani::any();
    let length: usize = kani::any();
    kani::assume(length <= bytes.len());
    let seen = &bytes[..length];
    let answer = probe(seen);
    let signed = length == HEADER && seen.first_chunk() == Some(b"MSCF");
    assert_eq!(answer == Probe::Foreign, !signed);
    if signed {
        assert_eq!(matches!(answer, Probe::Found(_)), seen[24] == 3 && seen[25] == 1);
    }
}
