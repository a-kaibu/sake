//! パレットの画像の索引とパレット、色抜きと、索引を持つ面の画素 (guest/d3dxtexpal.golden で測った物)。

use sake_num::{Absent, OrAbsent as _};

/// PALETTEENTRY の 256 個のバイト数。
const ENTRY_BYTES: usize = 1024;

/// パレットの画像の索引とパレット。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Indexed {
    /// 画素ごとの索引。上の行から並び、行の間は詰める。
    indices: Vec<u8>,
    /// 256 個の ARGB の色。画像に無い番号は不透明の白。
    colors: [u32; 256],
}

/// ARGB の色抜き。`key` が 0 でなく `color` と同じなら透明な黒。
const fn keyed(color: u32, key: u32) -> u32 {
    if key != 0 && color == key { 0 } else { color }
}

impl Indexed {
    /// 画像の色 `colors` (256 個まで) と画素ごとの索引から作る。
    ///
    /// # 契約
    /// - 後: 足りない色は 0xFFFF_FFFF @test(missing_colors_are_white)
    ///
    /// 篩型で絞らない: 色も索引もどの値でも (足りなければ足し、余れば捨てる)
    #[must_use]
    pub fn new(colors: &[u32], indices: Vec<u8>) -> Indexed {
        let mut all = [u32::MAX; 256];
        for (to, from) in all.iter_mut().zip(colors) {
            *to = *from;
        }
        Indexed { indices, colors: all }
    }

    /// 索引の指す ARGB の色を、B・G・R・A のバイトで並べた画素。
    ///
    /// # 契約
    /// - 後: 画素は索引の数の 4 倍のバイト @test(colors_follow_the_indices)
    ///
    /// 篩型で絞らない: 索引はどの値でも (色は 256 個ある)
    #[must_use]
    pub fn expanded(&self) -> Vec<u8> {
        self.indices.iter().flat_map(|&index| self.color(index).to_le_bytes()).collect()
    }

    /// 呼び出し元へ返す PALETTEENTRY (赤・緑・青・透明度) の並び。色抜きの色は 0 にする。
    ///
    /// # 契約
    /// - 後: 1024 バイト @test(the_key_clears_its_entry)
    ///
    /// 篩型で絞らない: 色抜きの色はどの値でも
    #[must_use]
    pub fn entries(&self, key: u32) -> Vec<u8> {
        let mut entries = Vec::with_capacity(ENTRY_BYTES);
        for &color in &self.colors {
            let [blue, green, red, alpha] = keyed(color, key).to_le_bytes();
            entries.extend_from_slice(&[red, green, blue, alpha]);
        }
        entries
    }

    /// 同じ大きさの D3DFMT_P8 の面の画素。索引のままで、色抜きはパレットだけに効く。
    ///
    /// # 契約
    /// - 後: 画像の索引 @test(sake::guests d3dxtexpal::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 引数が無い
    #[must_use]
    pub fn p8(&self) -> &[u8] {
        &self.indices
    }

    /// 同じ大きさの D3DFMT_A8P8 の面の画素。画素の色と同じ色を持つ最初の番号と、画素の透明度。
    ///
    /// # 契約
    /// - 後: 索引の指す色と、選んだ番号の色抜き後の色は赤・緑・青が同じ @test(the_chosen_entry_has_the_pixels_color)
    ///
    /// 篩型で絞らない: 色抜きの色はどの値でも
    #[must_use]
    pub fn a8p8(&self, key: u32) -> Vec<u8> {
        let colors = self.colors.map(|color| keyed(color, key));
        let mut bytes = Vec::new();
        for &index in &self.indices {
            let [blue, green, red, alpha] = keyed(self.color(index), key).to_le_bytes();
            let same = |color: &u32| color.to_le_bytes().starts_with(&[blue, green, red]);
            let found = (0..=u8::MAX).zip(&colors).find_map(|(number, color)| same(color).then_some(number));
            // 色抜き後の色はパレットにもあるので、必ず見つかる。
            bytes.extend_from_slice(&[found.absent(Absent::NotFound, index), alpha]);
        }
        bytes
    }

    fn color(&self, index: u8) -> u32 {
        self.colors.get(usize::from(index)).copied().absent(Absent::PastEnd, u32::MAX)
    }
}

#[cfg(test)]
mod tests;
