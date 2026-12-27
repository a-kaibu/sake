//! 0 の UUID の性質 (UuidCreateSequential の時刻と UUID の性質は sake-ole32-core)。Windows 実機との照合は guest/uuid.c の縦断試験。

use sake_ole32_core::guid::equality;

use super::NIL;

/// 任意の 16 バイトの UUID が [`NIL`] と同じなのは、全てのバイトが 0 のときだけ。
#[kani::proof]
#[kani::unwind(17)]
fn rpc_nil_uuid() {
    let id: [u8; 16] = kani::any();
    assert_eq!(equality(&id, &NIL), u32::from(u128::from_le_bytes(id) == 0));
}
