//! SHGetFileInfo が書く SHFILEINFOA の欄 (guest/seldir.golden)。

/// SHFILEINFOA の szDisplayName の位置。
const DISPLAY_AT: u32 = 12;
/// SHFILEINFOA の szTypeName の位置。
const TYPE_AT: u32 = 272;

/// SHFILEINFOA に書く値。
pub struct Filled<'a> {
    /// アイコンの番号。
    pub index: i32,
    /// 表示する名前の欄。
    pub name: &'a [u8],
    /// 種類の名前の欄。
    pub kind: &'a [u8],
}

impl Filled<'_> {
    /// 番地 `info` の構造体への書き込みを、書く順に返す: 先頭の 12 バイト (hIcon 0、番号、属性 0)、表示する名前、種類の名前。
    ///
    /// # 契約
    /// - 後: 欄の番地と中身 @test(sake::guests seldir::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (足すだけ)
    #[must_use]
    pub fn writes(&self, info: u32) -> [(u32, Vec<u8>); 3] {
        let mut head = vec![0; 4];
        head.extend_from_slice(&self.index.to_le_bytes());
        head.extend_from_slice(&[0; 4]);
        [(info, head), (info.wrapping_add(DISPLAY_AT), self.name.to_vec()), (info.wrapping_add(TYPE_AT), self.kind.to_vec())]
    }
}

#[cfg(test)]
mod tests;
