//! 記述の形。

/// モードの記述の形: DirectDraw 4 からの DDSURFACEDESC2 と、2 までの DDSURFACEDESC。
#[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
pub enum DescForm {
    /// 0x7c バイト。
    Second,
    /// 0x6c バイト。DDSURFACEDESC2 と同じ並びで、能力の最初の語で終わる。
    First,
}

impl DescForm {
    /// 記述の大きさ。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: DDSURFACEDESC2 なら 0x7c、DDSURFACEDESC なら 0x6c @test(sake::guests ddrate::the_default_host_matches_windows)
    #[must_use]
    pub const fn size(self) -> u32 {
        match self {
            Self::Second => 0x7c,
            Self::First => 0x6c,
        }
    }

    /// EnumDisplayModes の枠のうち、呼び返しへ渡す記述と引数と戻り先の他の分のバイト数。
    ///
    /// 呼び返しに入ったときのスタックポインタは、EnumDisplayModes に入ったときより版 1・2 で 0x280、版 4・7 で 0x1c0 だけ低い
    /// (Windows 実機 guest/ddresidue.golden)。呼び返しが書かずに読む語 (体験版 4025 の dmSize) は、この深さで決まる。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 記述の大きさと、引数二つと戻り先 (12) を足すと、測った深さになる @kani(ddraw_callback_depth) @test(sake::guests ddresidue::the_default_host_matches_windows)
    #[must_use]
    pub const fn frame(self) -> u32 {
        match self {
            Self::Second => 0x138,
            Self::First => 0x208,
        }
    }
}

/// 記述の大きさの欄 `size` が指す形。
///
/// # 契約
/// - 拒む: DDSURFACEDESC2 でも DDSURFACEDESC でもない大きさなら `None`
/// - 後: 大きさの形 @kani(ddraw_faces_join) @test(a_description_size_names_one_form)
#[must_use]
pub const fn form_of(size: u32) -> Option<DescForm> {
    if size == DescForm::Second.size() {
        Some(DescForm::Second)
    } else if size == DescForm::First.size() {
        Some(DescForm::First)
    } else {
        None
    }
}
