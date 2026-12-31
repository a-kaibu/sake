//! 装置の能力の写しの証明。

/// HAL の装置の caps: 任意の列挙の値で、D3DDEVCAPS_HWTRANSFORMANDLIGHT (0x10000) だけを立て、他のビットは変えない。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_hardware_transform() {
    let caps: [u8; 236] = kani::any();
    let out = super::with_transform(&caps);
    let at: usize = kani::any();
    kani::assume(at < 236);
    assert_eq!(out[at], if at == 2 { caps[at] | 1 } else { caps[at] });
}
