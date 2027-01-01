//! ゲストのメモリの領域: 実行器を使い回しても、前の実行の内容は見えない。

#[cfg(test)]
mod region {
    use sake_guestmem::region::{Region, RegionSource};
    use sake_ssa::x64::X64;

    /// 前の領域に書いた内容は、次の領域を (一度に、または少しずつ、前より長く) 伸ばしても見えない。長さの外は読み書きできない。
    fn starts_with_zeros(source: &mut impl RegionSource) {
        const LONG: u64 = 0x2_0010;
        for steps in [vec![LONG], vec![1, 0x1_0000, 0x1_0001, LONG]] {
            let mut region = source.region();
            assert!(!region.read(0, &mut [0]), "空の領域を読めた");
            for len in steps {
                let mut all = vec![0xAA; usize::try_from(len).unwrap()];
                region.reserve(len).unwrap();
                assert!(region.read(0, &mut all) && all.iter().all(|byte| *byte == 0), "{len:#x}");
                assert!(!region.read(len, &mut [0]) && !region.write(len, &[0]) && !region.zero(len..len.saturating_add(1)), "{len:#x} の外");
            }
            assert!(region.write(0, &vec![0xFF; usize::try_from(LONG).unwrap()]));
        }
    }

    #[test]
    fn the_next_region_starts_with_zeros() {
        starts_with_zeros(&mut sake_wasmi::Wasmi::new().unwrap());
        starts_with_zeros(&mut sake_wasmi::wide::Wasmi::<X64>::new().unwrap());
    }
}

/// wasmi の積和は一度だけ丸める (確かめる module が 1 を返す)。
#[test]
fn wasmi_multiply_adds_fuse() {
    use sake_wasm::fusion::MultiplyAdd;
    use sake_wasm::wide::dispatch::Engine;
    let mut engine = sake_wasmi::wide::Wasmi::<sake_ssa::arm64::Arm64>::new().unwrap();
    assert_eq!(engine.multiply_add(), MultiplyAdd::Once);
}
