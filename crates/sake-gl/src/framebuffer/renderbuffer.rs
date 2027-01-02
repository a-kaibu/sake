//! レンダーバッファー: テクスチャでない、描く先の画像。組の文脈どうしで共にする。

use sake_geom::Size;
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::samples;
use super::{Binding, RENDERBUFFER, hand_out};
use crate::error::GlError;
use crate::number::index;

/// 一辺の上限 (GL_MAX_RENDERBUFFER_SIZE)。
pub const MOST_SIDE: u32 = 16384;

/// 画素の数の上限 (超えれば GL_OUT_OF_MEMORY)。
const MOST_PIXELS: usize = 1 << 24;

/// 画素の持つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Holds {
    /// 色のビット数 (赤・緑・青・アルファ)。
    pub color: [u8; 4],
    /// 奥行きのビット数。
    pub depth: u8,
    /// ステンシルのビット数。
    pub stencil: u8,
}

/// 内部の形式 `internal` の画素の持つもの。
///
/// # 契約
/// - 拒む: 知らない形式は [`GlError::InvalidEnum`]
/// - 後: 色は一成分 8 ビット、奥行きは 32 ビット以下で持つ @test(sake-gl framebuffer::tests::formats_hold_one_kind)
pub const fn holds(internal: u32) -> Result<Holds, GlError> {
    const RGB: [u8; 4] = [8, 8, 8, 0];
    const RGBA: [u8; 4] = [8, 8, 8, 8];
    let (color, depth, stencil) = match internal {
        0x1907 | 0x8051 | 0x8d62 => (RGB, 0, 0),
        0x1908 | 0x8058 | 0x8056 | 0x8057 => (RGBA, 0, 0),
        0x1902 | 0x81a6 | 0x81a7 => ([0; 4], 24, 0),
        0x81a5 => ([0; 4], 16, 0),
        0x1901 | 0x8d48 => ([0; 4], 0, 8),
        0x84f9 | 0x88f0 => ([0; 4], 24, 8),
        _ => return Err(GlError::InvalidEnum),
    };
    Ok(Holds { color, depth, stencil })
}

/// 一つのレンダーバッファー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Renderbuffer {
    /// 内部の形式の語。
    pub internal: u32,
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 画素ごとの標本の数 (0 は一つだけ)。
    pub samples: u32,
    /// 色 (色の形式だけ)。下の行から。
    pub color: Vec<[u8; 4]>,
    /// 奥行き (面の固定小数点)。
    pub depth: Vec<u64>,
    /// ステンシル。
    pub stencil: Vec<u8>,
}

impl Renderbuffer {
    /// 作ったばかりのもの。
    pub const START: Renderbuffer = Renderbuffer { internal: 0x1908, width: 0, height: 0, samples: 0, color: Vec::new(), depth: Vec::new(), stencil: Vec::new() };

    /// 色の形式の画素を持つか。
    ///
    /// # 契約
    /// - 後: 大きさを決めた色の形式だけ真 @test(sake-gl framebuffer::tests::storage_is_sized_by_its_format)
    #[must_use]
    pub const fn colored(&self) -> bool {
        self.width > 0 && !self.color.is_empty()
    }

    /// 一つの標本の持つ画素の数。
    #[must_use]
    pub const fn plane(&self) -> usize {
        index(self.width).saturating_mul(index(self.height))
    }

    /// 大きさと形式と標本の数を決めて、画素を作り直す (glRenderbufferStorage、glRenderbufferStorageMultisample)。
    ///
    /// # 契約
    /// - 拒む: 知らない形式は [`GlError::InvalidEnum`]、標本の数は [`samples::rounded`]、負の大きさと上限の外は [`GlError::InvalidValue`]、多すぎる画素は
    ///   [`GlError::OutOfMemory`]。拒めば何も変えない
    /// - 後: 持つ面だけが幅と高さと標本の数の積の数の 0。標本は下の行からの面を順に並べる @test(sake-gl framebuffer::tests::storage_is_sized_by_its_format)
    pub fn store(&mut self, internal: u32, (samples, Size { width, height }): (i32, Size<i32>)) -> Result<(), GlError> {
        let held = holds(internal)?;
        let samples = samples::rounded(samples)?;
        let side = |given: i32| u32::try_from(given).ok().filter(|&given| given <= MOST_SIDE).ok_or(GlError::InvalidValue);
        let (width, height) = (side(width)?, side(height)?);
        let count = index(width).saturating_mul(index(height)).saturating_mul(index(samples.max(1)));
        if count > MOST_PIXELS {
            return Err(GlError::OutOfMemory);
        }
        let sized = |on: bool| if on { count } else { 0 };
        *self = Renderbuffer { internal, width, height, samples, color: vec![[0; 4]; sized(held.color != [0; 4])], depth: vec![0; sized(held.depth > 0)], stencil: vec![0; sized(held.stencil > 0)] };
        Ok(())
    }

    /// 問い合わせ (glGetRenderbufferParameteriv)。
    ///
    /// # 契約
    /// - 拒む: 知らない名前は [`GlError::InvalidEnum`]
    /// - 後: 大きさと形式とビット数。画素を作る前のビット数は 0 @test(sake-gl framebuffer::tests::storage_is_sized_by_its_format)
    pub fn parameter(&self, pname: u32) -> Result<u32, GlError> {
        let held = holds(self.internal)?;
        let [red, green, blue, alpha] = if self.width == 0 { [0; 4] } else { held.color };
        let bits = |own: u8| u32::from(if self.width == 0 { 0 } else { own });
        match pname {
            0x8d42 => Ok(self.width),
            0x8d43 => Ok(self.height),
            0x8d44 => Ok(self.internal),
            0x8d50 => Ok(u32::from(red)),
            0x8d51 => Ok(u32::from(green)),
            0x8d52 => Ok(u32::from(blue)),
            0x8d53 => Ok(u32::from(alpha)),
            0x8d54 => Ok(bits(held.depth)),
            0x8d55 => Ok(bits(held.stencil)),
            0x8cab => Ok(self.samples),
            _ => Err(GlError::InvalidEnum),
        }
    }
}

/// 組の文脈どうしが共にするレンダーバッファー。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Renderbuffers {
    /// 名前ごとのもの。`None` は glGenRenderbuffers の後、まだ結んでいない名前。
    names: BTreeMap<u32, Option<Renderbuffer>>,
}

impl Renderbuffers {
    /// 使っていない名前を作る (glGenRenderbuffers)。
    ///
    /// # 契約
    /// - 後: [`hand_out`] の通り @test(sake-gl framebuffer::tests::made_names_are_new)
    pub fn make(&mut self, count: i32) -> Result<Vec<u32>, GlError> {
        hand_out(&mut self.names, count)
    }

    /// 結ぶ名前 `name` のものを作る (glBindRenderbuffer)。
    ///
    /// # 契約
    /// - 拒む: 知らない相手は [`GlError::InvalidEnum`]
    /// - 後: 0 でなければ名前のものがある @test(sake-gl framebuffer::tests::bound_names_exist)
    pub fn create(&mut self, Binding { target, name }: Binding) -> Result<(), GlError> {
        if target != RENDERBUFFER {
            return Err(GlError::InvalidEnum);
        }
        if name != 0 {
            self.names.entry(name).or_default().get_or_insert(Renderbuffer::START);
        }
        Ok(())
    }

    /// 名前を消す (glDeleteRenderbuffers)。
    ///
    /// # 契約
    /// - 後: 名前が無くなる @test(sake-gl framebuffer::tests::bound_names_exist)
    pub fn delete(&mut self, names: &[u32]) {
        for name in names {
            self.names.remove(name);
        }
    }

    /// 名前がレンダーバッファーか (glIsRenderbuffer)。
    ///
    /// # 契約
    /// - 後: 一度でも結んだ名前なら真 @test(sake-gl framebuffer::tests::bound_names_exist)
    #[must_use]
    pub fn holds(&self, name: u32) -> bool {
        matches!(self.names.get(&name), Some(Some(_)))
    }

    /// 名前のもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 名前のもの @test(sake-gl framebuffer::tests::bound_names_exist)
    #[must_use]
    pub fn get(&self, name: u32) -> Option<&Renderbuffer> {
        self.names.get(&name)?.as_ref()
    }

    /// 名前のもの。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 名前のもの @test(sake-gl framebuffer::tests::bound_names_exist)
    pub fn get_mut(&mut self, name: u32) -> Option<&mut Renderbuffer> {
        self.names.get_mut(&name)?.as_mut()
    }
}
