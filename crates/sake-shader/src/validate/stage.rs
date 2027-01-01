//! シェーダーの段と、段で違う値。

use sake_save::Save;

use super::Fault;

/// シェーダーの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Stage {
    /// 頂点。
    Vertex,
    /// ピクセル。
    Pixel,
}

impl Stage {
    /// 元の番号 `index` が `most` を超えた誤り。頂点は二つ、ピクセルは一つの番号で報告する。
    ///
    /// # 契約
    /// - 後: 段ごとの誤り @test(sake::guests d3d9ps3::the_default_host_matches_windows)
    pub(super) fn out_of_range(self, index: u32, place: &str, most: u32) -> Vec<Fault> {
        let text = format!("Invalid reg num: {index} for {place} source param. Max allowed for this type is {most}.");
        match self {
            Stage::Vertex => vec![Fault::new(0x2AB, text.clone()), Fault::new(0x2AF, text)],
            Stage::Pixel => vec![Fault::new(0x167, text)],
        }
    }

    /// 段ごとの値。頂点なら `vertex`、ピクセルなら `pixel`。
    ///
    /// # 契約
    /// - 後: 段に合う方 @test(the_stage_picks_its_side)
    #[must_use]
    pub const fn pick<T: Copy>(self, vertex: T, pixel: T) -> T {
        match self {
            Stage::Vertex => vertex,
            Stage::Pixel => pixel,
        }
    }

    /// 版の語 `word` の段。
    ///
    /// # 契約
    /// - 拒む: シェーダーの版の語でなければ `None`
    /// - 後: 上の 16 ビットが 0xFFFE なら頂点、0xFFFF ならピクセル @kani(d3d9_shader_versions)
    #[must_use]
    pub const fn from_word(word: u32) -> Option<Stage> {
        match word >> 16 {
            0xFFFE => Some(Stage::Vertex),
            0xFFFF => Some(Stage::Pixel),
            _ => None,
        }
    }
}
