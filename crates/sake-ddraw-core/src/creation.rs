//! CreateSurface の記述の検査と、面の性質の語の計算。
//!
//! 検査の順は Windows 実機のもの (guest/ddcreate.golden・guest/ddmips.golden・guest/ddmany.golden)。実機は一つの記述にいくつも
//! 誤りがあるときに返すエラーが決まっているので、順も規則のうちである。

#[cfg(test)]
mod tests;
mod given;
mod request;
mod words;

pub use given::{Given, Refusal};
pub use request::Request;
pub use words::*;
use words::{KNOWN_CAPS, KNOWN_CAPS2, TEXTURE_CAPS2};

/// 一番大きい辺が `side` のミップマップの、1 画素までの段の数。
///
/// # 契約
/// - 後: 半分にして切り捨てることを繰り返して 1 になるまでの数 (0 なら 0) @kani(ddraw_mipmaps_end_at_one_pixel)
#[must_use]
pub const fn levels_of(side: u32) -> u32 {
    u32::BITS.saturating_sub(side.leading_zeros())
}

/// キューブマップの面の旗 `faces` のうち一番下の旗。
///
/// # 契約
/// - 後: 一番下のビットだけ (0 なら 0) @test(sake_ddraw_core::creation::tests::faces_come_from_the_top)
#[must_use]
pub const fn first_face(faces: u32) -> u32 {
    faces.isolate_lowest_one()
}

/// キューブマップの面の旗 `faces` を、一番上の旗から順に一つずつ。
///
/// # 契約
/// - 後: 面の旗だけを、大きい順に一度ずつ @test(sake_ddraw_core::creation::tests::faces_come_from_the_top)
#[must_use]
pub fn faces_below(faces: u32) -> Vec<u32> {
    let mut found = Vec::new();
    for face in [0x8000, 0x4000, 0x2000, 0x1000, 0x800, 0x400] {
        if faces & face != 0 {
            found.push(face);
        }
    }
    found
}

/// ビデオメモリの面の場所の旗。
///
/// # 契約
/// - 後: DDSCAPS_VIDEOMEMORY と、DDSCAPS_NONLOCALVIDMEM を指定していればそれ、ほかは DDSCAPS_LOCALVIDMEM @test(sake_ddraw_core::creation::tests::video_places_name_one_side)
#[must_use]
pub const fn video_caps(caps: u32) -> u32 {
    DDSCAPS_VIDEOMEMORY | if caps & DDSCAPS_NONLOCALVIDMEM != 0 { DDSCAPS_NONLOCALVIDMEM } else { DDSCAPS_LOCALVIDMEM }
}

/// 根の面の性質の最初の語のうち、場所を除いたもの。Flip の連鎖なら DDSCAPS_FRONTBUFFER を持つ。
///
/// # 契約
/// - 後: 場所の旗は無く、DDSCAPS_FLIP があれば DDSCAPS_FRONTBUFFER がある @test(sake_ddraw_core::creation::tests::roots_keep_no_place)
#[must_use]
pub const fn root_kind(caps: u32) -> u32 {
    let front = if caps & DDSCAPS_FLIP != 0 { DDSCAPS_FRONTBUFFER } else { 0 };
    caps & !PLACES | front
}

/// キューブマップとミップマップの面の組の一つの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// 根の面の性質の二つ目の語。
    pub caps2: u32,
    /// この面の面の旗 (キューブマップでなければ 0)。
    pub face: u32,
}

impl Member {
    /// この面の性質の二つ目の語。
    ///
    /// # 契約
    /// - 後: `face` が 0 でなければ、面の旗は `face` だけで DDSCAPS2_CUBEMAP がある @test(sake_ddraw_core::creation::tests::a_member_holds_one_face_bit)
    #[must_use]
    pub const fn face_caps2(self) -> u32 {
        let Member { caps2, face } = self;
        if face == 0 { caps2 } else { caps2 & !DDSCAPS2_FACES | DDSCAPS2_CUBEMAP | face }
    }
}

/// 記述の旗のうち、作った面や探した面の記述に指定のまま残るものを決める値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Kept {
    /// 記述の dwFlags。
    pub flags: u32,
    /// 記述の画素の形式の大きさの欄。
    pub format_size: u32,
}

impl Kept {
    /// CreateSurface の作る面に残る旗。`long` は DDSURFACEDESC2 を渡すインターフェイス。
    ///
    /// # 契約
    /// - 後: `long` で形式の大きさの欄が 0 でなければ指定の DDSD_FVF、他は 0 @test(sake_ddraw_core::creation::tests::kept_flags_come_from_the_request)
    #[must_use]
    pub const fn created(self, long: bool) -> u32 {
        if long && self.format_size != 0 { self.flags & DDSD_KEPT } else { 0 }
    }

    /// 形式の一覧から探した面の記述に残る旗。
    ///
    /// # 契約
    /// - 後: 指定の DDSD_TEXTURESTAGE と、形式の大きさの欄が 0 でなければ指定の DDSD_FVF @test(sake_ddraw_core::creation::tests::kept_flags_come_from_the_request)
    #[must_use]
    pub const fn searched(self) -> u32 {
        let kept = if self.format_size == 0 { DDSD_TEXTURESTAGE } else { DDSD_TEXTURESTAGE | DDSD_KEPT };
        self.flags & kept
    }
}

/// キューブマップの面の旗。
///
/// # 契約
/// - 後: DDSCAPS2_CUBEMAP があれば面の旗の部分、他は 0 @test(sake_ddraw_core::creation::tests::faces_need_a_cube_map)
#[must_use]
pub const fn cube_faces(caps2: u32) -> u32 {
    if caps2 & DDSCAPS2_CUBEMAP != 0 { caps2 & DDSCAPS2_FACES } else { 0 }
}

/// ミップマップの根の段の数と、面の段。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Level {
    /// 根の面の段の数。
    pub levels: u32,
    /// この面の段 (根は 0)。
    pub level: u32,
}

impl Level {
    /// この面の記述の段の数。
    ///
    /// # 契約
    /// - 拒む: 段の数より深い段は `None` @test(sake_ddraw_core::creation::tests::deeper_levels_count_fewer)
    /// - 後: 段の数から段を引いた数 @test(sake_ddraw_core::creation::tests::deeper_levels_count_fewer)
    #[must_use]
    pub const fn left(self) -> Option<u32> {
        self.levels.checked_sub(self.level)
    }
}

/// Flip の連鎖の一つの面。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    /// 根の面の性質の最初の語。
    pub caps: u32,
    /// 表の面を 0 とする順。
    pub position: u32,
}

impl Link {
    /// この面の性質の最初の語。
    ///
    /// # 契約
    /// - 後: 表の面だけが DDSCAPS_FRONTBUFFER を保ち、次の面が DDSCAPS_BACKBUFFER を持つ @test(sake_ddraw_core::creation::tests::a_chain_has_one_front_and_one_back)
    #[must_use]
    pub const fn link_caps(self) -> u32 {
        match self.position {
            0 => self.caps,
            1 => self.caps & !DDSCAPS_FRONTBUFFER | DDSCAPS_BACKBUFFER,
            _later => self.caps & !DDSCAPS_FRONTBUFFER,
        }
    }
}

/// 記述の旗 `flags` に、幅と高さの片方だけがあるか。
///
/// # 契約
/// - 後: DDSD_WIDTH と DDSD_HEIGHT の一方だけがあれば真 @test(sake_ddraw_core::creation::tests::half_a_size_is_one_flag)
#[must_use]
pub const fn half_sized(flags: u32) -> bool {
    !matches!(flags & SIZED, 0 | SIZED)
}

/// 根の面の性質の二つ目の語: ミップマップの下の段の旗を落とし、キューブマップの面の旗は一番下の一つにする。
///
/// # 契約
/// - 後: DDSCAPS2_MIPMAPSUBLEVEL は無く、面の旗は多くても一つ @test(sake_ddraw_core::creation::tests::roots_keep_one_face)
#[must_use]
pub const fn root_caps2(caps2: u32) -> u32 {
    let caps2 = caps2 & !DDSCAPS2_MIPMAPSUBLEVEL;
    let faces = if caps2 & DDSCAPS2_CUBEMAP != 0 { caps2 & DDSCAPS2_FACES } else { 0 };
    if faces == 0 { caps2 } else { caps2 & !DDSCAPS2_FACES | first_face(faces) }
}

/// 面の性質の四つの語。
pub type CapsWords = [u32; 4];

/// 付いている面の性質と、GetAttachedSurface の求める性質。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holding {
    /// 付いている面の性質。
    pub has: CapsWords,
    /// 求める性質。
    pub asked: CapsWords,
}

/// 付いている面の性質 `has` が、GetAttachedSurface の求める性質 `asked` に当たるか。
///
/// # 契約
/// - 後: 求めるどの語のビットも全て持てば真。求めるビットが一つも無ければ偽 @test(sake_ddraw_core::creation::tests::a_surface_answers_its_own_bits)
#[must_use]
pub fn answers(Holding { has, asked }: Holding) -> bool {
    has.iter().zip(asked).all(|(&has, asked)| asked & !has == 0) && asked.iter().any(|&word| word != 0)
}
