//! 機械の描画のアダプター。DXGI が列挙し、Direct3D 12 が LUID で探す、同じ二つ。

use sake_save::Save;

/// アダプターの LUID (メモリの並び)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub struct Luid([u8; 8]);

impl Luid {
    /// 並び `bytes` の LUID。
    #[must_use]
    pub const fn new(bytes: [u8; 8]) -> Luid {
        Luid(bytes)
    }

    /// メモリの並び。
    #[must_use]
    pub const fn bytes(self) -> [u8; 8] {
        self.0
    }
}

/// 機械のアダプター。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum DisplayAdapter {
    /// 画面の出力を持つもの。アダプターを選ばない呼び出しはこれを使う。
    #[save(1)]
    Screen,
    /// 出力の無いソフトウェアのもの。
    #[save(2)]
    Software,
}

impl DisplayAdapter {
    /// 列挙の順の全て。
    pub const ALL: [DisplayAdapter; 2] = [DisplayAdapter::Screen, DisplayAdapter::Software];

    /// LUID。
    ///
    /// # 契約
    /// - 後: アダプターごとに違う LUID @test(sake::guests d3d12given::the_default_host_matches_windows) @kani(luids_name_their_adapters)
    #[must_use]
    pub const fn luid(self) -> Luid {
        match self {
            DisplayAdapter::Screen => Luid([0x00, 0xA1, 0, 0, 0, 0, 0, 0]),
            DisplayAdapter::Software => Luid([0x00, 0xA2, 0, 0, 0, 0, 0, 0]),
        }
    }

    /// LUID `luid` のアダプター。
    ///
    /// # 契約
    /// - 拒む: 機械に無い LUID なら `None`
    /// - 後: [`DisplayAdapter::luid`] が `luid` のアダプター @test(sake::guests d3d12given::the_default_host_matches_windows) @kani(luids_name_their_adapters)
    #[must_use]
    pub fn with_luid(luid: Luid) -> Option<DisplayAdapter> {
        DisplayAdapter::ALL.into_iter().find(|adapter| adapter.luid() == luid)
    }
}

#[cfg(kani)]
mod proofs {
    use super::{DisplayAdapter, Luid};

    /// 全ての LUID とアダプター: LUID で引けるのは、その LUID を持つアダプターだけ。
    #[kani::proof]
    #[kani::unwind(10)]
    fn luids_name_their_adapters() {
        let (luid, adapter): (Luid, DisplayAdapter) = (kani::any(), kani::any());
        assert!((DisplayAdapter::with_luid(luid) == Some(adapter)) == (adapter.luid() == luid));
    }
}
