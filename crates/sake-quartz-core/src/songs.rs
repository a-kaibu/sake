//! 読み込んだ音楽。

use kome::IoId;
use sake_host::SoundStream;
use sake_ordered::BTreeMap;
use sake_save::Save;

#[cfg(test)]
mod tests;

/// 読み込んだ音楽と、読み込み中のファイル。
#[derive(Debug, Default, Save)]
pub struct Songs {
    /// 音楽のファイルの中身 (流れごと)。
    pub files: BTreeMap<SoundStream, Vec<u8>>,
    /// 読み込み中のファイルを頼んだフィルタグラフのポインタ (要求の番号ごと、ゲストの quartz の読み込みの続き)。
    pub reads: BTreeMap<IoId, u32>,
    /// 作った流れの数。
    made: u32,
}

impl Songs {
    /// 中身 `file` の音楽の新しい流れ。
    ///
    /// # 契約
    /// - 拒む: 番号を使い切れば `None` で何も変えない
    /// - 後: どの音の流れとも違う番号で中身を覚える @test(sake::quartz quartz::a_song_goes_to_the_host)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Option<SoundStream>)]
    pub fn insert(&mut self, file: &[u8]) -> Option<SoundStream> {
        let stream = SoundStream(crate::time::numbered(self.made)?);
        self.made = self.made.checked_add(1)?;
        self.files.insert(stream, file.to_vec());
        Some(stream)
    }
}
