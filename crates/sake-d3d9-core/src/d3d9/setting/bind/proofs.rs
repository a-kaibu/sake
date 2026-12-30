//! 流れの割合の証明。

use super::takes_frequency;

/// 受ける割合は、0 でなく、インデックスと実体の印の両方は無く、実体の印は 0 番の流れに付かないもの。
#[kani::proof]
#[kani::unwind(1)]
fn d3d9_stream_frequencies() {
    let (stream, setting): (u32, u32) = (kani::any(), kani::any());
    let (indexed, instanced) = (setting >> 30 & 1 == 1, setting >> 31 == 1);
    assert_eq!(takes_frequency(stream, setting), setting != 0 && !(indexed && instanced) && !(instanced && stream == 0));
}
