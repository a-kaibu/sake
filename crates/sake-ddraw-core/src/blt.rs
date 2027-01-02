//! Blt の計画: 旗と DDBLTFX と面の種類から、する仕事を決める。
//!
//! 誤りの順は Windows 実機のもの (guest/ddmix.golden・guest/ddflags.golden・guest/ddpaint.golden)。

use sake_raster::surface::blit::Mirror;
use sake_raster::surface::plane::Format;

/// DDBLT_COLORFILL。
pub const DDBLT_COLORFILL: u32 = 0x400;
/// DDBLT_DDFX。
pub const DDBLT_DDFX: u32 = 0x800;
/// DDBLT_DDROPS。
pub const DDBLT_DDROPS: u32 = 0x1000;
/// DDBLT_KEYDEST。
pub const DDBLT_KEYDEST: u32 = 0x2000;
/// DDBLT_KEYDESTOVERRIDE。
pub const DDBLT_KEYDESTOVERRIDE: u32 = 0x4000;
/// DDBLT_KEYSRC。
pub const DDBLT_KEYSRC: u32 = 0x8000;
/// DDBLT_KEYSRCOVERRIDE。
pub const DDBLT_KEYSRCOVERRIDE: u32 = 0x1_0000;
/// DDBLT_ROP。
pub const DDBLT_ROP: u32 = 0x2_0000;
/// DDBLT_ROTATIONANGLE。
pub const DDBLT_ROTATIONANGLE: u32 = 0x4_0000;
/// DDBLT_DEPTHFILL。
pub const DDBLT_DEPTHFILL: u32 = 0x200_0000;
/// DDBLTFX_ARITHSTRETCHY。
pub const DDBLTFX_ARITHSTRETCHY: u32 = 0x1;
/// DDBLTFX_MIRRORLEFTRIGHT。
pub const DDBLTFX_MIRRORLEFTRIGHT: u32 = 0x2;
/// DDBLTFX_MIRRORUPDOWN。
pub const DDBLTFX_MIRRORUPDOWN: u32 = 0x4;
/// DDBLTFX_ROTATE180。
pub const DDBLTFX_ROTATE180: u32 = 0x10;
/// DDBLTFX_ROTATE270。
pub const DDBLTFX_ROTATE270: u32 = 0x20;
/// DDBLTFX_ROTATE90。
pub const DDBLTFX_ROTATE90: u32 = 0x40;

/// 何かを塗る転送の塗る値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Paint(pub u32);

/// Blt の旗と DDBLTFX の求める仕事。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Work {
    /// 転送元を写す。
    Copy {
        /// 鏡映。
        mirror: Mirror,
        /// 透かす転送元の色 (渡されたままの値)。
        key: Option<u32>,
    },
    /// 転送先を一つの値で塗る。
    Paint(Paint),
    /// 転送元の無い鏡映。転送先の矩形を確かめた後で DDERR_EXCEPTION になる。
    MirrorOfNothing,
}

/// 仕事を決める前に断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// DDERR_INVALIDPARAMS。
    Params,
    /// DDERR_INVALIDOBJECT。
    Object,
    /// DDERR_NOCOLORKEYHW。
    NoColorKey,
    /// DDERR_NODDROPSHW。
    NoDdrops,
    /// DDERR_NOROTATIONHW。
    NoRotation,
    /// DDERR_NOSTRETCHHW。
    NoStretch,
    /// DDERR_NORASTEROPHW。
    NoRasterOperation,
}

impl Refusal {
    /// API の返す HRESULT。
    #[must_use]
    pub const fn code(self) -> u32 {
        match self {
            Refusal::Params => 0x8007_0057,
            Refusal::Object => 0x8876_0082,
            Refusal::NoColorKey => 0x8876_00dc,
            Refusal::NoDdrops => 0x8876_0240,
            Refusal::NoRotation => 0x8876_0122,
            Refusal::NoStretch => 0x8876_0136,
            Refusal::NoRasterOperation => 0x8876_0118,
        }
    }
}

/// Blt の呼び出しのうち、[`plan`] の見るところ: 旗と、渡された DDBLTFX の欄 (渡されなければ 0)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Asked {
    /// dwFlags。
    pub flags: u32,
    /// dwDDFX。
    pub effects: u32,
    /// dwROP。
    pub operation: u32,
    /// dwFillColor (共用体 dwFillDepth)。
    pub fill: u32,
    /// ddckSrcColorkey の低い値。
    pub source_key: u32,
}

/// 転送元の面のうち、[`plan`] の見るところ: SetColorKey で決めたキー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SourceKey(pub Option<u32>);

/// 転送先の面のうち、[`plan`] の見るところ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Onto {
    /// 深度の面か。
    pub depth: bool,
    /// 画素の形式。
    pub format: Format,
}

/// DDBLTFX を要る旗か。
///
/// # 契約
/// - 後: DDBLT_KEYSRC・DDBLT_KEYDEST・DDBLT_WAIT と、意味の無い旗のほかがあれば真。偽なら [`plan`] は DDBLTFX の欄を見ない
///   @test(sake_ddraw_core::blt::tests::flags_without_effects_ignore_them)
#[must_use]
pub const fn needs_fx(flags: u32) -> bool {
    flags & (DDBLT_COLORFILL | DDBLT_DDFX | DDBLT_DDROPS | DDBLT_KEYDESTOVERRIDE | DDBLT_KEYSRCOVERRIDE | DDBLT_ROP | DDBLT_ROTATIONANGLE | DDBLT_DEPTHFILL) != 0
}

/// Blt の旗と DDBLTFX と、転送先と転送元 (あれば) から、する仕事を決める。
///
/// # 契約
/// - 前: `asked` の DDBLTFX の欄は、[`needs_fx`] の旗があれば渡されたもの
/// - 拒む: 上から順に: 宛先のキーの差し替えは [`Refusal::NoColorKey`]。DDBLT_KEYSRC は、転送元が無ければ [`Refusal::Object`]、キーが無いか、キーの差し替えと一緒なら [`Refusal::Params`]。
///   DDBLT_KEYDEST は [`Refusal::Params`]。ROP と、塗り・DDFX・DDROPS・角度の組は [`Refusal::Params`]。
///   転送元のある塗りと、面の種類に合わない塗りは [`Refusal::Params`]。塗りの無いときの DDFX・DDROPS・角度の二つ以上の組は [`Refusal::Params`]。
///   扱わない効果 (Y の伸縮の算法・回転・DDROPS・ROP) はそれぞれの「装置に無い」誤り。転送元も塗る値も鏡映も無ければ [`Refusal::Params`]
/// - 後: 写しか、塗る値か、転送元の無い鏡映 @kani(ddraw_blt_plan) @test(sake::guests ddmix::the_default_host_matches_windows) @test(sake::guests ddflags::the_default_host_matches_windows) @test(sake::guests ddpaint::the_default_host_matches_windows)
///
/// # Errors
/// 上の「拒む」の理由。
pub fn plan(asked: &Asked, onto: Onto, from: Option<SourceKey>) -> Result<Work, Refusal> {
    let flags = asked.flags;
    if flags & DDBLT_KEYDESTOVERRIDE != 0 {
        return Err(Refusal::NoColorKey);
    }
    let kept = match (flags & DDBLT_KEYSRC != 0, from) {
        (true, None) => return Err(Refusal::Object),
        // 実機: キーの差し替えと一緒なら、決めたキーがあっても断る。
        (true, Some(_)) if flags & DDBLT_KEYSRCOVERRIDE != 0 => return Err(Refusal::Params),
        (true, Some(from)) => Some(from.0.ok_or(Refusal::Params)?),
        (false, _) => None,
    };
    if flags & DDBLT_KEYDEST != 0 {
        return Err(Refusal::Params);
    }
    let fills = flags & (DDBLT_COLORFILL | DDBLT_DEPTHFILL);
    let shapes = flags & (DDBLT_DDFX | DDBLT_DDROPS | DDBLT_ROTATIONANGLE);
    if flags & DDBLT_ROP != 0 && fills | shapes != 0 {
        return Err(Refusal::Params);
    }
    if fills != 0 {
        let wanted = if onto.depth { fills == DDBLT_DEPTHFILL } else { fills & DDBLT_COLORFILL != 0 };
        return if wanted && from.is_none() { Ok(Work::Paint(Paint(asked.fill))) } else { Err(Refusal::Params) };
    }
    if shapes.count_ones() > 1 {
        return Err(Refusal::Params);
    }
    let mirror = match shapes {
        DDBLT_DDROPS => return Err(Refusal::NoDdrops),
        DDBLT_ROTATIONANGLE => return Err(Refusal::NoRotation),
        DDBLT_DDFX => mirrored(asked.effects)?,
        _ => Mirror::default(),
    };
    if flags & DDBLT_ROP != 0
        && let Some(paint) = raster_operation(asked.operation, onto.format)?
    {
        return Ok(Work::Paint(paint));
    }
    if from.is_none() {
        return if mirror == Mirror::default() { Err(Refusal::Params) } else { Ok(Work::MirrorOfNothing) };
    }
    let key = if flags & DDBLT_KEYSRCOVERRIDE != 0 { Some(asked.source_key) } else { kept };
    Ok(Work::Copy { mirror, key })
}

/// DDBLTFX の効果の旗 `effects` の鏡映。
///
/// # 契約
/// - 拒む: DDBLTFX_ARITHSTRETCHY は [`Refusal::NoStretch`]、次に直角の回転は [`Refusal::NoRotation`]
/// - 後: 左右と上下の鏡映。ほかの旗は見ない @kani(ddraw_blt_plan) @test(sake::guests ddflags::the_default_host_matches_windows)
const fn mirrored(effects: u32) -> Result<Mirror, Refusal> {
    if effects & DDBLTFX_ARITHSTRETCHY != 0 {
        return Err(Refusal::NoStretch);
    }
    if effects & (DDBLTFX_ROTATE180 | DDBLTFX_ROTATE270 | DDBLTFX_ROTATE90) != 0 {
        return Err(Refusal::NoRotation);
    }
    Ok(Mirror { across: effects & DDBLTFX_MIRRORLEFTRIGHT != 0, down: effects & DDBLTFX_MIRRORUPDOWN != 0 })
}

/// ラスター演算 `operation` が転送先を塗る値。
///
/// # 契約
/// - 拒む: SRCCOPY・BLACKNESS・WHITENESS と 0 のほかは [`Refusal::NoRasterOperation`]
/// - 後: SRCCOPY は `None` (写し)。BLACKNESS は 0、WHITENESS は色のビットを全て、0 は全てのビットを立てた値 @kani(ddraw_blt_plan) @test(sake::guests ddpaint::the_default_host_matches_windows)
const fn raster_operation(operation: u32, format: Format) -> Result<Option<Paint>, Refusal> {
    const SRCCOPY: u32 = 0x00CC_0020;
    const BLACKNESS: u32 = 0x0000_0042;
    const WHITENESS: u32 = 0x00FF_0062;
    match operation {
        SRCCOPY => Ok(None),
        BLACKNESS => Ok(Some(Paint(0))),
        // 実機: 32 ビットの形式は、上の 8 ビットにアルファや深度があっても、下の 24 ビットだけを塗る。
        WHITENESS if format.bytes() == 4 => Ok(Some(Paint(0x00FF_FFFF))),
        WHITENESS | 0 => Ok(Some(Paint(u32::MAX))),
        _ => Err(Refusal::NoRasterOperation),
    }
}

/// 表示装置がビデオメモリの X8R8G8B8 に書く値: 使わない 8 ビットは 0。
///
/// # 契約
/// - 後: 下の 24 ビット @test(sake_ddraw_core::blt::tests::the_unused_byte_is_cleared)
#[must_use]
pub const fn without_unused_byte(raw: u32) -> u32 {
    raw & 0x00ff_ffff
}

#[cfg(test)]
mod tests;

/// DDBLTFAST_SRCCOLORKEY。
pub const DDBLTFAST_SRCCOLORKEY: u32 = 0x1;
/// DDBLTFAST_DESTCOLORKEY。
pub const DDBLTFAST_DESTCOLORKEY: u32 = 0x2;

/// 旗の求めるキーが面に無い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NoKey;

/// BltFast の旗が使う色のキー。`source` は転送元の面のキー。
///
/// Windows 実機 (CI 49718657378 の ddkey): 両方の旗が立つと DD_OK で、キーに一致する画素も写す。
/// kikizake の edge-fast-bothkeys はキー 0 と一致する元の画素を含まず、この違いを判別できない。
///
/// # 契約
/// - 拒む: 転送先のキーの旗だけか、キーの無い面に転送元のキーの旗なら `NoKey` @kani(ddraw_fast_key)
/// - 後: 転送元のキーの旗だけなら面のキー、両方か無ければキー無し @kani(ddraw_fast_key)
pub fn fast_key(flags: u32, source: Option<u32>) -> Result<Option<u32>, NoKey> {
    match flags & (DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY) {
        DDBLTFAST_SRCCOLORKEY => source.map(Some).ok_or(NoKey),
        DDBLTFAST_DESTCOLORKEY => Err(NoKey),
        _ => Ok(None),
    }
}
