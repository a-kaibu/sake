//! テクスチャの段 (D3DTEXTURESTAGESTATETYPE の演算と引数) の色。
//!
//! 節: D3D9.STAGE.OP (単精度の式で、段ごとに 0 から 1 で止める)、D3D9.STAGE.NOTEX (テクスチャの無い段の引数は、色が 1 でアルファが CURRENT のもの)、
//! D3D9.STAGE.DISABLE・MULTI (COLOROP が DISABLE の段で終わる)、D3D9.STAGE.ALPHADISABLE、D3D9.STAGE.PASTOP、D3D9.STAGE.BUMP (凹凸の段の次の段の座標を
//! 動かす)、D3D9.STAGE.BUMPCHAIN (続く段のある凹凸の段は何も書かず、前にテクスチャの足りない段があればその段から先が消える)。

mod chain;

pub(super) use self::chain::Chain;
use self::chain::Registers;

mod step;

use self::step::{Work, Step, Opacity};

mod varied;

pub(super) use self::varied::Varied;
use self::varied::Pixel;

mod argument;

use self::argument::{Source, Destination, Argument, Combine};

mod operation;

use self::operation::{Operation, Share, Part, Gain};

mod live;
mod modulate;
use self::modulate::{Modulate, Unsampled};
mod plain;
pub(super) use self::plain::{Plain, Modulated};

mod read;

use self::read::{placed, read};

use sake_num::{Absent, OrAbsent as _};

use super::program::{CONSTANTS, Held, Inputs, PixelProgram, Place, SAMPLERS, Shade};
use super::aniso::Footprint;
use super::color::Rgba;
use super::format::Format;
use super::texgen::Coordinates;
use super::texture::{Sums, Texture};
use crate::single::narrow;

/// テクスチャの段の数。
pub(super) const STAGES: usize = 8;

/// 一つの段。
#[derive(Clone, Debug)]
pub struct Stage<'a> {
    /// 色の演算。
    color: Combine,
    /// アルファの演算。
    alpha: Combine,
    /// テクスチャ。
    texture: Option<Texture<'a>>,
    /// 座標の作り方。
    pub(super) coordinates: Coordinates,
    /// 次の段の座標を動かす行列 (D3DTSS_BUMPENVMAT00・01・10・11)。
    bump: [f32; 4],
    /// 明るさに掛ける値と足す値 (D3DTSS_BUMPENVLSCALE・BUMPENVLOFFSET)。
    luminance: [f32; 2],
    /// 答えの置き場。
    into: Destination,
}

/// 段の演算の番号と引数の語: 演算、零番目・一つ目・二つ目の引数。
pub type Words = (u32, [u32; 3]);

impl<'a> Stage<'a> {
    /// 画素シェーダーの読む段: テクスチャと座標だけを持つ。
    ///
    /// # 契約
    /// - 後: 演算の無い段にテクスチャと座標を持たせたもの @test(sake::guests d3d8ps::the_default_host_matches_windows)
    #[must_use]
    pub fn sampled(mut self, texture: Option<Texture<'a>>, coordinates: Coordinates, (bump, luminance): ([f32; 4], [f32; 2])) -> Self {
        self.bump = bump;
        self.luminance = luminance;
        self.texture = texture;
        self.coordinates = coordinates;
        self
    }

    /// 色とアルファの演算の語 `color`・`alpha` と、テクスチャの段。
    ///
    /// # 契約
    /// - 拒む: 演算の読む引数が、測っていない色や印なら `None`
    /// - 後: 演算を解いた段 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    #[must_use]
    pub fn new(color: Words, alpha: Words, texture: Option<Texture<'a>>, coordinates: Coordinates, (bump, luminance): ([f32; 4], [f32; 2])) -> Option<Self> {
        Some(Stage { color: Combine::of(color.0, color.1)?, alpha: Combine::of(alpha.0, alpha.1)?, texture, coordinates, bump, luminance, into: Destination::Current })
    }

    /// 答えを D3DTSS_RESULTARG の値 `register` の置き場に置く段。
    ///
    /// # 契約
    /// - 拒む: CURRENT (1) と TEMP (5) でないか、TEMP に置く段の演算が PREMODULATE か凹凸か列挙に無い番号なら `None` (画素を測っていない)
    /// - 後: 置き場を持つ段 @test(sake::guests d3d8temp::the_default_host_matches_windows)
    #[must_use]
    pub fn writing(mut self, register: u32) -> Option<Self> {
        self.into = match register {
            1 => Destination::Current,
            5 if !self.premodulates() && !matches!(self.color.operation, Operation::Bump { .. } | Operation::Unlisted { .. }) && !matches!(self.alpha.operation, Operation::Unlisted { .. }) => Destination::Temp,
            _ => return None,
        };
        Some(self)
    }

    /// 次の段のテクスチャを掛けるか (PREMODULATE)。
    ///
    /// # 契約
    /// - 後: 色かアルファの演算が PREMODULATE なら真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn premodulates(&self) -> bool {
        let ahead = Operation::First { ahead: true };
        self.color.operation == ahead || self.alpha.operation == ahead
    }

    /// 段を使うか。
    ///
    /// # 契約
    /// - 後: 色の演算が DISABLE でなければ真。テクスチャの無い段は、色の演算がテクスチャの引数を読むなら使わない (凹凸の演算は読まない) @test(sake::guests d3d8scene::the_default_host_matches_windows)
    pub(super) fn is_on(&self) -> bool {
        let operation = self.color.operation;
        let reads = self.color.uses(Source::Texture) && !matches!(operation, Operation::Bump { .. });
        operation != Operation::Disable && (self.texture.is_some() || !reads)
    }

    /// 演算がテクスチャを読むか。
    ///
    /// # 契約
    /// - 後: 色かアルファの演算が読めば真 @test(sake::guests d3d8scene::the_default_host_matches_windows)
    fn uses_texture(&self) -> bool {
        self.color.uses_texture() || self.alpha.uses(Source::Texture) || self.alpha.operation == Operation::Mix(Share::Texture)
    }
}

#[cfg(test)]
mod proptests {
    use proptest::prelude::*;

    use super::{Coordinates, Operation, Stage};
    use crate::fixed3d::CoordinateCodes;

    proptest! {
        #[test]
        fn only_current_and_temp_hold_a_result(register in any::<u32>(), color in 1_u32..27, alpha in 1_u32..27) {
            let coordinates = Coordinates::of(CoordinateCodes { index: 0, flags: 0 }, [0.0; 16]);
            let made = coordinates.and_then(|coordinates| Stage::new((color, [1; 3]), (alpha, [1; 3]), None, coordinates, ([0.0; 4], [0.0; 2])));
            prop_assert!(made.is_some());
            let refused = matches!(Operation::of(color), Operation::First { ahead: true } | Operation::Bump { .. }) || Operation::of(alpha) == (Operation::First { ahead: true });
            let held = made.and_then(|stage| stage.writing(register)).is_some();
            prop_assert_eq!(held, register == 1 || register == 5 && !refused);
        }
    }
}
