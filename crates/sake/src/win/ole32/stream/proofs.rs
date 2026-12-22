//! HGLOBAL の上の流れの証明 (cargo kani)。

use super::refused;
use crate::win::cases::Ole32Case;
use crate::win::ole32::com::{Released, released};

/// 受ける引数は、0 でない HGLOBAL と 0 でない fDeleteOnRelease の組だけ。参照 1 で作った流れは、最初の Release で消える。
/// 参照がそれより多ければ、一つ減らして残る。
#[kani::proof]
#[kani::unwind(1)]
fn ole32_stream_request() {
    let (memory, delete): (u32, u32) = (kani::any(), kani::any());
    match refused(memory, delete) {
        None => assert!(memory != 0 && delete != 0),
        Some(Ole32Case::NullHglobal) => assert!(memory == 0),
        Some(Ole32Case::KeepOnRelease) => assert!(memory != 0 && delete == 0),
        Some(_) => panic!("他の拒む形は無い"),
    }
    let refs: u32 = kani::any();
    match released(refs) {
        None => assert!(refs == 0),
        Some(Released::Last) => assert!(refs == 1),
        Some(Released::Left(left)) => assert!(refs > 1 && left.get() == refs - 1),
    }
}
