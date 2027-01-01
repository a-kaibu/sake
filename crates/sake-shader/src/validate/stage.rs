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

/// 流れの命令を持つ版と段。誤りの番号は四つで違う。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Dialect {
    /// vs_3_0。
    Vertex3,
    /// ps_3_0。
    Pixel3,
    /// vs_2_x。
    Vertex2x,
    /// ps_2_x。
    Pixel2x,
}

impl Dialect {
    /// vs_3_0・ps_3_0・vs_2_x・ps_2_x の順の値から、この版の値。
    ///
    /// # 契約
    /// - 後: 版に合う値 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    #[must_use]
    pub const fn pick<T: Copy>(self, [vertex3, pixel3, vertex2x, pixel2x]: [T; 4]) -> T {
        match self {
            Dialect::Vertex3 => vertex3,
            Dialect::Pixel3 => pixel3,
            Dialect::Vertex2x => vertex2x,
            Dialect::Pixel2x => pixel2x,
        }
    }

    /// 誤りの文に出る版の名前。
    ///
    /// # 契約
    /// - 後: 版の名前 @test(sake::guests d3d9sm2x::the_default_host_matches_windows)
    pub(super) const fn target(self) -> &'static str {
        self.pick(["vs_3_0", "ps_3_0", "vs_2_x", "ps_2_x"])
    }
}
