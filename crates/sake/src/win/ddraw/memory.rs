//! 面の画素のメモリの場所 (DDSCAPS_SYSTEMMEMORY・DDSCAPS_VIDEOMEMORY・DDSCAPS_LOCALVIDMEM・DDSCAPS_NONLOCALVIDMEM)。

use super::{DDSCAPS_LOCALVIDMEM, DDSCAPS_NONLOCALVIDMEM, DDSCAPS_OFFSCREENPLAIN, DDSCAPS_SYSTEMMEMORY, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY};

/// 画素のメモリの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Memory {
    /// システムメモリ。
    System,
    /// 表示の装置のメモリ。
    Local,
    /// 表示の装置が使うシステムのメモリ (AGP)。
    NonLocal,
}

impl Memory {
    /// ビデオメモリかだけを決めた面の場所。
    ///
    /// # 契約
    /// - 後: `video` なら `Local`、他は `System`
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(bool) -> Memory)]
    pub(super) const fn of(video: bool) -> Memory {
        if video { Memory::Local } else { Memory::System }
    }

    /// GetCaps・GetSurfaceDesc が返す場所の性質。
    ///
    /// # 契約
    /// - 後: 場所の DDSCAPS の旗 (ビデオメモリは DDSCAPS_VIDEOMEMORY と、装置の側かの一つ) @kani(ddraw_named_memory) @test(sake::guests ddvidmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子ごとの決まった値を返すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn caps(self) -> u32 {
        match self {
            Memory::System => DDSCAPS_SYSTEMMEMORY,
            Memory::Local => DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM,
            Memory::NonLocal => DDSCAPS_VIDEOMEMORY | DDSCAPS_NONLOCALVIDMEM,
        }
    }
}

/// CreateSurface の性質が名指すメモリの場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Named {
    /// 作れる場所。
    At(Memory),
    /// 矛盾する組 (DDERR_INVALIDCAPS)。
    Invalid,
    /// 測っていない組。
    Unmeasured,
}

/// メモリの場所の旗の全て。
pub(super) const PLACES: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM;

/// 連鎖でない面の性質 `caps` が名指すメモリの場所 (Windows 実機 guest/ddvidmem.golden・guest/ddtexmem.golden)。
///
/// # 契約
/// - 後: 名指さなければ装置のメモリ、名指せばその場所。DDSCAPS_VIDEOMEMORY の無い DDSCAPS_LOCALVIDMEM か DDSCAPS_NONLOCALVIDMEM、装置の側が二つ、システムとビデオの両方は `Invalid`。他の組は `Unmeasured` @kani(ddraw_named_memory) @test(sake::guests ddvidmem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (ビットを見るだけ)
#[flux_rs::spec(fn(u32) -> Named)]
pub(super) const fn named(caps: u32) -> Named {
    const LOCAL: u32 = DDSCAPS_VIDEOMEMORY | DDSCAPS_LOCALVIDMEM;
    const NONLOCAL: u32 = DDSCAPS_VIDEOMEMORY | DDSCAPS_NONLOCALVIDMEM;
    const BOTH: u32 = LOCAL | NONLOCAL;
    const CONFLICT: u32 = DDSCAPS_SYSTEMMEMORY | DDSCAPS_VIDEOMEMORY;
    match caps & PLACES {
        0 | DDSCAPS_VIDEOMEMORY | LOCAL => Named::At(Memory::Local),
        NONLOCAL => Named::At(Memory::NonLocal),
        DDSCAPS_SYSTEMMEMORY => Named::At(Memory::System),
        DDSCAPS_LOCALVIDMEM | DDSCAPS_NONLOCALVIDMEM | BOTH | CONFLICT => Named::Invalid,
        _ => Named::Unmeasured,
    }
}

/// 主面でない面の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Shape {
    /// DDSCAPS_OFFSCREENPLAIN。
    Plain,
    /// DDSCAPS_TEXTURE。
    Texture,
    /// 種類の旗が無い。
    Untyped,
}

impl Shape {
    /// GetCaps・GetSurfaceDesc が返す種類の旗。
    ///
    /// # 契約
    /// - 後: 種類の DDSCAPS の旗 (種類の無い面は 0) @kani(ddraw_surface_kind) @test(sake::guests ddtexmem::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子ごとの決まった値を返すだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn caps(self) -> u32 {
        match self {
            Shape::Plain => DDSCAPS_OFFSCREENPLAIN,
            Shape::Texture => DDSCAPS_TEXTURE,
            Shape::Untyped => 0,
        }
    }
}

/// CreateSurface の性質が名指す面の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Shaped {
    /// 作れる種類。
    As(Shape),
    /// 矛盾する組 (DDERR_INVALIDCAPS)。
    Invalid,
    /// 測っていない組。
    Unmeasured,
}

/// 連鎖でも主面でも深度でもない面の種類の旗 `kind` ([`PLACES`] と DDSCAPS_3DDEVICE を除いた性質) が名指す種類。
///
/// # 契約
/// - 後: 旗が無ければ `Untyped`、DDSCAPS_OFFSCREENPLAIN・DDSCAPS_TEXTURE の一つならその種類、両方は `Invalid`。他の旗は `Unmeasured` @kani(ddraw_surface_kind) @test(sake::guests ddtexmem::the_default_host_matches_windows)
///
/// 篩型で絞らない: 旗はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Shaped)]
pub(super) const fn shaped(kind: u32) -> Shaped {
    const BOTH: u32 = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_TEXTURE;
    match kind {
        0 => Shaped::As(Shape::Untyped),
        DDSCAPS_OFFSCREENPLAIN => Shaped::As(Shape::Plain),
        DDSCAPS_TEXTURE => Shaped::As(Shape::Texture),
        BOTH => Shaped::Invalid,
        _ => Shaped::Unmeasured,
    }
}
