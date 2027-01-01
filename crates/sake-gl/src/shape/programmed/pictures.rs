//! プログラムの `sampler1D`・`sampler2D` が引くテクスチャ。単位の今の 1D・2D のテクスチャを、Direct3D と同じ標本の規則で引く
//! (互換パックは Direct3D の上で描く)。読むのは段を選ばない見つけ方で、縮めると広げるが同じもの。

use sake_geom::Size;
use sake_glsl::{Built, Kind};
use sake_num::{Absent, OrAbsent as _};
use sake_raster::shading::paint::Picture;
use sake_raster::shading::texture::{Reach, Sampler};

use crate::context::Context;
use crate::shared::Shared;
use crate::texture::level::{At, Base, Keep, Level};
use crate::texture::object::{Grow, Params, Wrap};
use crate::texture::Target;

/// 段 `level` の画素を、下の行から赤・緑・青・アルファの順に並べる。
fn rgba(level: &Level) -> Vec<u8> {
    let looks = level.looks();
    let opaque = looks.internal.base == Base::Rgb;
    let mut made = Vec::new();
    for row in 0..looks.height {
        for column in 0..looks.width {
            let color = level.texel(At { column, row }).absent(Absent::PastEnd, [0.0; 4]);
            let mut bytes = color.map(crate::texture::level::byte);
            if opaque {
                let [.., alpha] = &mut bytes;
                *alpha = u8::MAX;
            }
            made.extend(bytes);
        }
    }
    made
}

/// 揃っていないテクスチャと、束ねの無い単位の値 (黒で不透明)。
fn black() -> Picture {
    let sampler = Sampler { reduction: sake_raster::shading::texture::Reduction::Weighted, blends: [false; 3], reach: [Reach::Clamp; 3], bias: 0.0, range: [0.0; 2], border: [0.0; 4], anisotropy: 1 };
    Picture::new(vec![0, 0, 0, u8::MAX], Size { width: 1, height: 1 }, sampler)
}

/// 見つけ方 `params` の、段を選ばない取り方。描けない見つけ方は `None`。
fn sampler(params: &Params) -> Option<Sampler> {
    let shrink = params.shrink.step().1;
    let grow = params.grow == Grow::Linear;
    if shrink != grow {
        return None;
    }
    let reach = |wrap: Wrap| match wrap {
        Wrap::Repeat => Some(Reach::Wrap),
        // GL_CLAMP の周りの四つの混ぜは縁の色に寄るので描かない。
        Wrap::Clamp => (!grow).then_some(Reach::Clamp),
    };
    let [across, up] = params.wrap;
    Some(Sampler { reduction: sake_raster::shading::texture::Reduction::Weighted, blends: [grow, grow, false], reach: [reach(across)?, reach(up)?, Reach::Clamp], bias: 0.0, range: [0.0; 2], border: [0.0; 4], anisotropy: 1 })
}

impl Context {
    /// 単位 `unit` の、型 `kind` が引くテクスチャ。描けない形は `None`。
    fn picture(&self, shared: &Shared, (unit, kind): (u32, Kind)) -> Option<Picture> {
        let bound = self.textures.bound_at(unit);
        let (target, params) = if kind == Kind::Sampler1D { (Target::Line, bound.held.line.params) } else { (Target::Plane, bound.held.plane.params) };
        let object = self.textures.object_of(shared, &bound, target);
        let Some(chain) = object.chain(&params) else { return Some(black()) };
        let [level] = chain.as_slice() else { return None };
        let looks = level.looks();
        let plain = looks.border == 0 && matches!(looks.internal.base, Base::Rgb | Base::Rgba) && looks.internal.keep == Keep::Bytes;
        let Ok(width) = u16::try_from(looks.width) else { return None };
        let Ok(height) = u16::try_from(looks.height) else { return None };
        let sampler = sampler(&params)?;
        plain.then(|| Picture::new(rgba(level), Size { width, height }, sampler))
    }

    /// 命令 `built` の標本の型の一様変数ごとのテクスチャ。`values` は一様変数の値。描けない形があれば `None`。
    pub(super) fn pictures(&self, shared: &Shared, built: &Built, values: &[[u32; 4]]) -> Option<Vec<Picture>> {
        let mut start = 0_usize;
        let mut made = Vec::new();
        for uniform in &built.uniforms {
            if uniform.kind.is_sampler() {
                let unit = values.get(start).map(|[unit, ..]| *unit).absent(Absent::PastEnd, 0);
                made.push(self.picture(shared, (unit, uniform.kind))?);
            }
            start = start.saturating_add(uniform.registers());
        }
        Some(made)
    }

    /// 今のプログラムの型の違う標本の変数が、同じ単位を指すか。指していれば描く呼び出しは GL_INVALID_OPERATION。
    ///
    /// # 契約
    /// - 後: プログラムが無ければ偽 @test(sake::guests gl2texture1d::the_default_host_matches_windows)
    #[must_use]
    pub(crate) fn samplers_clash(&self, shared: &Shared) -> bool {
        let Some((built, values)) = shared.shaders.built(self.program) else { return false };
        let mut start = 0_usize;
        let mut seen: Vec<(u32, Kind)> = Vec::new();
        for uniform in &built.uniforms {
            if uniform.kind.is_sampler() {
                let unit = values.get(start).map(|[unit, ..]| *unit).absent(Absent::PastEnd, 0);
                if seen.iter().any(|&(other, kind)| other == unit && kind != uniform.kind) {
                    return true;
                }
                seen.push((unit, uniform.kind));
            }
            start = start.saturating_add(uniform.registers());
        }
        false
    }
}
