//! 頂点のレジスタの詰め方と、テクスチャの標本の口。

use smallvec::SmallVec;
use crate::shading::sizes::Extent;
use crate::shading::run::Pick;
use super::*;
use super::super::run::Lane;

/// 頂点シェーダーの答え。
#[derive(Clone, Debug, Default)]
pub(super) struct Vertices {
    /// 同次の座標の位置。
    pub(super) places: SmallVec<[[f32; PARTS]; 8]>,
    /// 頂点ごとに続けて並べた、画素シェーダーに渡す値。
    pub(super) values: SmallVec<[f32; 32]>,
    /// 一つの頂点の値の数。
    pub(super) width: usize,
    /// 頂点ごとに続けて並べた、画素シェーダーに補間せずに渡す語。
    pub(super) held: SmallVec<[u32; 8]>,
    /// 一つの頂点の語の数。
    pub(super) held_width: usize,
}

impl Vertices {
    /// 番号 `index` の頂点の、補間しない語。
    ///
    /// # 契約
    /// - 後: 外の番号は無し @test(sake::guests d3d11flat::the_default_host_matches_windows)
    pub(super) fn held(&self, index: u32) -> &[u32] {
        let start = host_len(index).saturating_mul(self.held_width);
        self.held.get(start..start.saturating_add(self.held_width)).absent_default(Absent::PastEnd)
    }

    /// 番号 `index` の頂点。
    ///
    /// # 契約
    /// - 後: 外の番号は、数でない位置 (何も塗らない) @test(a_drawn_square_samples_an_unpainted_target)
    pub(super) fn corner(&self, index: u32) -> Corner<'_> {
        let at = host_len(index);
        let start = at.saturating_mul(self.width);
        Corner {
            position: self.places.get(at).copied().absent(Absent::PastEnd, [f32::NAN; PARTS]),
            values: self.values.get(start..start.saturating_add(self.width)).absent_default(Absent::PastEnd),
        }
    }
}

/// 開いたテクスチャと取り方。
#[derive(Debug)]
pub(super) struct Sheets<'a> {
    /// 資源の口ごとの、テクスチャと今のバイト。
    pub(super) textures: Vec<Option<(&'a Texture, Rc<Vec<u8>>)>>,
    /// 取り方の口ごとの取り方。
    pub(super) samplers: Vec<Option<&'a Sampler>>,
}

impl Sheets<'_> {
    /// 資源の口と取り方の口が両方結び付いているときの、テクスチャ・今のバイト・取り方。
    fn bound(&self, view: usize, sampler: usize) -> Option<(&Texture, &[u8], &Sampler)> {
        let (texture, bytes) = self.textures.get(view)?.as_ref()?;
        Some((texture, bytes, self.samplers.get(sampler)?.as_ref()?))
    }
}

impl Sampling for Sheets<'_> {
    /// 標本。
    ///
    /// # 契約
    /// - 後: 結び付けていない口は 0 @test(a_drawn_square_samples_an_unpainted_target)
    fn sample(&self, view: usize, sampler: usize, at: &Register, level: Level<'_>, reference: Option<&Lane>, moved: [i32; 3]) -> Register {
        let Some((texture, bytes, sampler)) = self.bound(view, sampler) else { return [NONE; PARTS] };
        texture.sample(bytes, sampler, at, level, reference, moved)
    }

    /// まとめ読み。
    ///
    /// # 契約
    /// - 後: 結び付けていない口は 0 @test(sake::guests d3d11gather::the_default_host_matches_windows)
    fn gather(&self, view: usize, sampler: usize, at: &Register, pick: &Pick) -> Register {
        let Some((texture, bytes, sampler)) = self.bound(view, sampler) else { return [NONE; PARTS] };
        texture.gather(bytes, sampler, at, pick)
    }

    /// 大きさ。
    ///
    /// # 契約
    /// - 後: 結び付けていない口はすべて 0 で段は無い @test(sake::guests d3d11sizes::the_default_host_matches_windows)
    fn extent(&self, view: usize, level: u32) -> Extent {
        let Some(Some((texture, _))) = self.textures.get(view) else { return Extent::default() };
        texture.surfaces.extent(level)
    }

    /// テクセル。
    ///
    /// # 契約
    /// - 後: 結び付けていない口は 0 @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    fn texel(&self, view: usize, at: &Register) -> Register {
        let Some(Some((texture, bytes))) = self.textures.get(view) else { return [NONE; PARTS] };
        texture.texels_at(bytes, at)
    }
}

/// 頂点の要素の、四つの語。
///
/// # 契約
/// - 後: 無い要素は 0・0・0・1、頂点のバイトの外は 0 @test(vertex_fields_fill_the_missing_parts)
pub(in crate::shading) fn field(bytes: &[u8], field: Field) -> [u32; PARTS] {
    let mut made = [0, 0, 0, 1.0f32.to_bits()];
    for (at, made) in made.iter_mut().enumerate() {
        match field {
            Field::Singles(count) if at >= count => {}
            Field::Singles(_) => *made = u32::from_le_bytes(bytes.as_chunks::<4>().0.get(at).copied().absent(Absent::PastEnd, [0; 4])),
            Field::Bytes => *made = (f32::from(bytes.get(at).copied().absent(Absent::PastEnd, 0)) / 255.0).to_bits(),
        }
    }
    made
}
