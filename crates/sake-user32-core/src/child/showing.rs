//! 見える親の中で子を見せる道。

#[cfg(test)]
mod tests;

use crate::ancestry::listed;
use crate::styles::{WS_CLIPCHILDREN, WS_CLIPSIBLINGS};
use crate::window::Family;

/// WS_EX_TRANSPARENT。
const WS_EX_TRANSPARENT: u32 = 0x0000_0020;

/// 見せた子の枠と背景をいつ描くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawing {
    /// 見せる間 (guest/mcivideo.golden・clipmove.golden)。
    Now,
    /// 最初の WM_PAINT の処理 (guest/childshow.golden)。
    Later,
}

impl Drawing {
    /// 様式 `style` の見える親の中で見せた子の枠と背景をいつ描くか。子の下にも描く親では、親の WM_PAINT の後まで待つ。
    ///
    /// # 契約
    /// - 後: WS_CLIPCHILDREN の親なら見せる間、他は最初の WM_PAINT の処理 @kani(user_child_drawing) @test(sake::guests clipmove::the_default_host_matches_windows) @test(sake::guests childshow::the_default_host_matches_windows)
    #[must_use]
    pub const fn under(style: u32) -> Self {
        if style & WS_CLIPCHILDREN != 0 { Self::Now } else { Self::Later }
    }
}

/// 子の下の見える子孫。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Below {
    /// 見える子孫は無い。
    Bare,
    /// 見える子孫がある。
    Filled,
}

/// 見える親の中で見せる子と、その親。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    /// 子の様式。
    pub style: u32,
    /// 子の拡張の様式。
    pub ex_style: u32,
    /// 子の下。
    pub below: Below,
    /// 親の様式。
    pub parent_style: u32,
    /// 親の家族の中の位置。
    pub parent_family: Family,
}

/// 子を見せる道。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Showing {
    /// それ自身も子の親の中で、枠と背景をその場で描く。親は何も受け取らない。
    Inline,
    /// 親を消し直して見せ、枠と背景はこの時に描く。
    Revealed(Drawing),
}

/// 子を見せられない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 透き通る子 (WS_EX_TRANSPARENT)。
    Transparent,
    /// それ自身も子の WS_CLIPCHILDREN の親の中の、見える子孫のある子か、WS_CLIPSIBLINGS と WS_CLIPCHILDREN の揃わない子。
    Nested,
}

/// 見える親の中で子 `child` を見せる道。
///
/// # 契約
/// - 拒む: [`Unmeasured`] の形 (Windows で測っていない)
/// - 後: 親が WS_CLIPCHILDREN でなければ [`Drawing::Later`] の消し直し。WS_CLIPCHILDREN の親が重なるウィンドウなら [`Drawing::Now`] の消し直し、子なら [`Showing::Inline`] @test(showing_matches_a_decision_list) @test(sake::guests childshow::the_default_host_matches_windows) @test(sake::guests sfxpress::the_default_host_matches_windows)
pub const fn showing(child: Shown) -> Result<Showing, Unmeasured> {
    if child.ex_style & WS_EX_TRANSPARENT != 0 {
        return Err(Unmeasured::Transparent);
    }
    let drawing = Drawing::under(child.parent_style);
    match drawing {
        Drawing::Later => Ok(Showing::Revealed(drawing)),
        Drawing::Now if listed(child.parent_family) => Ok(Showing::Revealed(drawing)),
        Drawing::Now => {
            let both = WS_CLIPSIBLINGS | WS_CLIPCHILDREN;
            if child.style & both == both && matches!(child.below, Below::Bare) { Ok(Showing::Inline) } else { Err(Unmeasured::Nested) }
        }
    }
}
