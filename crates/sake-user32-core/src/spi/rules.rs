//! 引数だけで決まる規則: スクリーンセーバーの設定、SPI_GETANIMATION の形、古い版の枠の太さ。

use crate::cases::User32Case;

#[cfg(kani)]
mod proofs;

/// SPI_GETSCREENSAVEACTIVE。
pub(super) const SAVER_GET: u32 = 0x10;
/// SPI_SETSCREENSAVEACTIVE。
const SAVER_SET: u32 = 0x11;
/// SPIF_SENDCHANGE。
const SEND_CHANGE: u32 = 2;
/// SPI_GETSCREENSAVEACTIVE で測った fWinIni の最も大きい値 (SPIF_UPDATEINIFILE | SPIF_SENDCHANGE)。
const SAVER_GET_FLAGS: u32 = 3;
/// SPI_SETSCREENSAVEACTIVE で測った、BOOL でない uiParam。
const SAVER_NOT_BOOL: u32 = 5;

/// スクリーンセーバーの設定の規則を決める引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SaverCall {
    /// 操作。
    pub action: u32,
    /// uiParam。
    pub param: u32,
    /// pvParam が NULL か。
    pub null: bool,
    /// fWinIni。
    pub flags: u32,
}

/// スクリーンセーバーの設定の操作の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Saver {
    /// 今の設定を書いて TRUE。
    Read,
    /// 書く先が無い: 最後のエラーを ERROR_NOACCESS にして FALSE。
    NoPlace,
    /// 変える求めを受けて TRUE。
    Accepted,
    /// 変える求めを断って FALSE。
    Refused,
}

/// SystemParametersInfoA(`action`, `param`, 出力先 (`null` なら NULL), `flags`) の、スクリーンセーバーの設定としての結果。
///
/// # 契約
/// - 拒む: 読む操作の 0 でない uiParam、3 を超える fWinIni、NULL の出力先と 0 でない fWinIni の組、変える操作の SPIF_UPDATEINIFILE (利用者の設定をレジストリに書く) と、0・1・5 でない uiParam (測っていない) は、その場合
/// - 後: 他の操作なら `None`。読む操作は [`Saver::Read`] か (NULL なら) [`Saver::NoPlace`]、変える操作は uiParam が 0 か 1 なら [`Saver::Accepted`]、5 なら [`Saver::Refused`] (出力先は見ない) @test(sake::guests spisaver::the_default_host_matches_windows) @kani(user_saver) @test(saver_rules_accept_only_measured_arguments)
pub const fn saver(SaverCall { action, param, null, flags }: SaverCall) -> Result<Option<Saver>, User32Case> {
    match action {
        SAVER_GET if param != 0 => Err(User32Case::UnmeasuredUiParam),
        SAVER_GET if flags > SAVER_GET_FLAGS || (null && flags != 0) => Err(User32Case::UnmeasuredWinIni),
        SAVER_GET => Ok(Some(if null { Saver::NoPlace } else { Saver::Read })),
        SAVER_SET if flags & !SEND_CHANGE != 0 => Err(User32Case::UnmeasuredWinIni),
        SAVER_SET => match param {
            0 | 1 => Ok(Some(Saver::Accepted)),
            SAVER_NOT_BOOL => Ok(Some(Saver::Refused)),
            _ => Err(User32Case::UnmeasuredUiParam),
        },
        _ => Ok(None),
    }
}

/// SPI_GETANIMATION の形を決める大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AnimationCall {
    /// uiParam。
    pub param: u32,
    /// ANIMATIONINFO の cbSize。
    pub size: u32,
}

/// SPI_GETANIMATION の答えの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AnimationShape {
    /// ANIMATIONINFO を書いて TRUE。
    Filled,
    /// iMinAnimate を 0 にして、最後のエラーを変えずに FALSE。
    Zeroed,
    /// 何も書かず、最後のエラーを変えずに FALSE。
    Refused,
}

/// SPI_GETANIMATION の uiParam `param` と cbSize `size` の答えの形 (Windows 実機 guest/spianim.golden。Delphi の VCL は
/// uiParam 0 で呼ぶ)。
///
/// # 契約
/// - 後: cbSize が 8 でなければ Refused、8 で uiParam も 8 なら Filled、8 で uiParam が他なら Zeroed @test(sake::guests spianim::the_default_host_matches_windows) @kani(user_animation_shape) @test(the_animation_shape_depends_on_the_two_sizes)
#[must_use]
pub const fn animation_shape(AnimationCall { param, size }: AnimationCall) -> AnimationShape {
    const ANIMATION_INFO_LEN: u32 = 8;
    match (size == ANIMATION_INFO_LEN, param == ANIMATION_INFO_LEN) {
        (false, _) => AnimationShape::Refused,
        (true, true) => AnimationShape::Filled,
        (true, false) => AnimationShape::Zeroed,
    }
}


/// NONCLIENTMETRICS の iBorderWidth と iPaddedBorderWidth の、実行ファイルの版で変わる形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BorderForm {
    /// 版 4.0 から 6.0 より前: iPaddedBorderWidth を iBorderWidth に足して 0 にする。
    Folded,
    /// 版 6.0 から: 二つの欄のまま。
    Separate,
}

/// iBorderWidth と iPaddedBorderWidth。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Borders {
    /// iBorderWidth。
    pub border: u32,
    /// iPaddedBorderWidth。
    pub padded: u32,
}

impl BorderForm {
    /// 版 6.0 で測った [`Borders`] の、この形での値。
    ///
    /// # 契約
    /// - 後: `Folded` は iBorderWidth に iPaddedBorderWidth を足して iPaddedBorderWidth を 0 にし、`Separate` は変えない @test(folding_keeps_the_total_width) @test(sake::guests spi400::the_default_host_matches_windows)
    #[must_use]
    pub const fn borders(self, Borders { border, padded }: Borders) -> Borders {
        match self {
            Self::Folded => Borders { border: crate::masks::Grown { base: border, by: padded }.total(), padded: 0 },
            Self::Separate => Borders { border, padded },
        }
    }
}
