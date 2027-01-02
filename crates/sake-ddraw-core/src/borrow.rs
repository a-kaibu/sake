//! 処理の関数が借りるものと、表の引き方。

use kome::Resource;
use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::ComObject;
use sake_raster::surface::plane::Rect;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Halt, refuse_fault};

use crate::device7::broken;
use crate::cases::DdrawCase;
use crate::devices::Edition;
use crate::faces::SurfaceVersion;
use crate::objects::{Kind, Table};
use crate::planes::{Clipper, Palette};
use crate::sizes::{self, Refs};
use crate::surface::Surface;

/// 面の関数が借りるもの: オブジェクトの表とゲストのメモリ。
pub struct Surfaces<'a> {
    /// オブジェクトの表。
    pub table: &'a mut Table,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

impl Surfaces<'_> {
    /// ゲストの `N` 個の 32 ビットの語 (小さい端)。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn words<const N: usize>(&mut self, at: Va) -> Result<[u32; N], Halt> {
        let bytes = self.read(at, N.saturating_mul(4))?;
        let mut out = [0; N];
        for (word, chunk) in out.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *word = u32::from_le_bytes(*chunk);
        }
        Ok(out)
    }

    /// 語の列を `at` へ書く。
    ///
    /// # Errors
    ///
    /// 書けなければ扱わない使い方。
    pub fn put_words(&mut self, at: Va, words: &[u32]) -> Result<(), Halt> {
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        self.put(at, &bytes)
    }

    /// 既にあるオブジェクト `object` をゲストへ渡す: 参照を一つ増やしてから番地を `out` へ書く (受け取った側が Release する COM の決まり)。
    ///
    /// # Errors
    ///
    /// DirectDraw のオブジェクトでないか書けない出力先なら扱わない使い方。参照の数があふれれば上限。
    pub fn lend(&mut self, out: Va, object: ComObject) -> Result<(), Halt> {
        self.table.retain(object, 1)?;
        self.put(out, &object.0.to_le_bytes())
    }

    /// ゲストの `len` バイトを読む。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn read(&mut self, at: Va, len: usize) -> Result<Vec<u8>, Halt> {
        refuse_fault(self.guest.read_vec(at, len), DdrawCase::UnreadableArgs)
    }

    /// ゲストの `at` から `N` バイトを読む。確保しない。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn array<const N: usize>(&mut self, at: Va) -> Result<[u8; N], Halt> {
        refuse_fault(self.guest.read(at), DdrawCase::UnreadableArgs)
    }

    /// ゲストの語を読む。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn word(&mut self, at: Va) -> Result<u32, Halt> {
        refuse_fault(self.guest.read(at).map(u32::from_le_bytes), DdrawCase::UnreadableArgs)
    }

    /// RECT を読む (NULL なら `None`)。
    ///
    /// # Errors
    ///
    /// 読めなければ扱わない使い方。
    pub fn rect(&mut self, at: Va) -> Result<Option<Rect>, Halt> {
        if at.get() == 0 {
            return Ok(None);
        }
        let bytes = self.array(at)?;
        Ok(Some(Rect::from_bytes(bytes)))
    }

    /// ゲストへ書く。
    ///
    /// # Errors
    ///
    /// 書けなければ扱わない使い方。
    pub fn put(&mut self, at: Va, bytes: &[u8]) -> Result<(), Halt> {
        refuse_fault(self.guest.write(at, bytes), DdrawCase::UnwritableOut)
    }
}

impl Table {
    /// インターフェイス `this` の本体。本体を持たないオブジェクトは自ら。
    ///
    /// # 契約
    /// - 後: 版ごとのインターフェイスなら本体の番地、ほかは `this` @test(ddraw_lookups_lead_to_the_surface) @test(sake::guests ddfaces::the_default_host_matches_windows)
    #[must_use]
    pub fn core_of(&self, this: u32) -> u32 {
        self.objects.get(&this).and_then(|object| object.kind.core()).absent(Absent::NotFound, this)
    }

    /// インターフェイス `this` の状態。
    ///
    /// # Errors
    ///
    /// DirectDraw のオブジェクトでなければ扱わない使い方。
    pub fn kind(&self, this: u32) -> Result<&Kind, Halt> {
        self.objects.get(&this).map(|object| &object.kind).ok_or(Halt::Refused(DdrawCase::NotDirectDrawObject.into()))
    }

    /// [`Table::kind`] の書き換える形。
    ///
    /// # Errors
    ///
    /// DirectDraw のオブジェクトでなければ扱わない使い方。
    pub fn kind_mut(&mut self, this: u32) -> Result<&mut Kind, Halt> {
        self.objects.get_mut(&this).map(|object| &mut object.kind).ok_or(Halt::Refused(DdrawCase::NotDirectDrawObject.into()))
    }

    /// インターフェイス `this` の面。
    ///
    /// # Errors
    ///
    /// 面のインターフェイスでなければ扱わない使い方。
    pub fn surface(&self, this: u32) -> Result<&Surface, Halt> {
        match self.kind(self.core_of(this))? {
            Kind::Surface(surface) => Ok(surface),
            Kind::Device(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } | Kind::SurfaceFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }

    /// [`Table::surface`] の書き換える形。
    ///
    /// # Errors
    ///
    /// 面のインターフェイスでなければ扱わない使い方。
    pub fn surface_mut(&mut self, this: u32) -> Result<&mut Surface, Halt> {
        let core = self.core_of(this);
        match self.objects.get_mut(&core).map(|object| &mut object.kind) {
            Some(Kind::Surface(surface)) => Ok(surface),
            Some(_) => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// `this` の参照を数えるオブジェクト。IDirect3D は初めに問い合わせた DirectDraw が、テクスチャは面を作った版が数える。
    ///
    /// # 契約
    /// - 後: IDirect3D なら DirectDraw のインターフェイス、テクスチャなら面を作った版、ほかは `this` @test(ddraw_references_count_on_their_owner) @test(sake::guests ddshare::the_default_host_matches_windows)
    #[must_use]
    pub fn counted(&self, this: u32) -> u32 {
        match self.objects.get(&this).map(|object| &object.kind) {
            Some(Kind::Direct3d { owner, version: _ }) => *owner,
            Some(Kind::Texture { core } | Kind::DeviceFace { core } | Kind::MaterialFace { core }) => *core,
            Some(Kind::Device7(device)) => match device.early.as_ref().map(|early| early.edition) {
                Some(Edition::First { counts }) => counts,
                Some(Edition::Second | Edition::Third) | None => this,
            },
            Some(Kind::Gamma { .. } | Kind::DrawFace { .. } | Kind::SurfaceFace { .. } | Kind::Device(_) | Kind::Surface(_) | Kind::Palette(_) | Kind::Clipper(_) | Kind::VertexBuffer7(_) | Kind::Viewport(_) | Kind::Material(_) | Kind::Light(_) | Kind::ExecuteBuffer(_)) | None => this,
        }
    }

    /// インターフェイス `this` の参照を `count` 増やし、増やした後の数を返す。
    ///
    /// # Errors
    ///
    /// DirectDraw のオブジェクトでなければ扱わない使い方。参照の数があふれれば上限。
    pub fn retain(&mut self, this: ComObject, count: u32) -> Result<u32, Halt> {
        let at = self.counted(this.0);
        let Some(object) = self.objects.get_mut(&at) else { return Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())) };
        object.refs = sizes::lent(Refs(object.refs), count).ok_or(Halt::Exhausted(Resource::Objects))?;
        Ok(object.refs)
    }

    /// インターフェイス `this` の色表。
    ///
    /// # Errors
    ///
    /// 色表でなければ扱わない使い方。
    pub fn palette_mut(&mut self, this: u32) -> Result<&mut Palette, Halt> {
        match self.objects.get_mut(&this).map(|object| &mut object.kind) {
            Some(Kind::Palette(palette)) => Ok(palette),
            Some(_) => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// インターフェイス `this` のクリッパ。
    ///
    /// # Errors
    ///
    /// クリッパでないか、Initialize の前なら扱わない使い方。
    pub fn clipper_mut(&mut self, this: u32) -> Result<&mut Clipper, Halt> {
        match self.objects.get_mut(&this).map(|object| &mut object.kind) {
            Some(Kind::Clipper(clipper)) if clipper.pending => Err(Halt::Refused(DdrawCase::Uninitialized.into())),
            Some(Kind::Clipper(clipper)) => Ok(clipper),
            Some(_) => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
            None => Err(Halt::Refused(DdrawCase::NotDirectDrawObject.into())),
        }
    }

    /// 面のインターフェイス `this` の版。
    ///
    /// # Errors
    ///
    /// 面のインターフェイスでなければ扱わない使い方。
    pub fn surface_version(&self, this: u32) -> Result<SurfaceVersion, Halt> {
        match self.kind(this)? {
            Kind::Surface(surface) => Ok(surface.faces.made()),
            Kind::SurfaceFace { core: _, version } => Ok(*version),
            Kind::Device(_) | Kind::DrawFace { .. } | Kind::Palette(_) | Kind::Clipper(_) | Kind::Direct3d { .. } | Kind::Texture { .. } | Kind::Gamma { .. } | Kind::Device7(_) | Kind::VertexBuffer7(_) | Kind::DeviceFace { .. } | Kind::Viewport(_) | Kind::Material(_) | Kind::ExecuteBuffer(_) | Kind::Light(_) | Kind::MaterialFace { .. } => Err(Halt::Refused(DdrawCase::OtherDirectDrawKind.into())),
        }
    }
}

#[cfg(test)]
pub(crate) mod bench;
#[cfg(test)]
mod tests;
