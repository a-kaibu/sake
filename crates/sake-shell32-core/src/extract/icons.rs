//! ExtractIconA の番号の意味と、アイコンの組と像の読み方 (guest/iconnumbers.golden)。

/// 番号が指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Picked {
    /// -1: 組の数。
    Count(u32),
    /// 並びの何番目の組か。
    Group(usize),
    /// 無い組。
    Out,
}

/// 並びがディレクトリの順の組 (番号の組はその番号、名前の組は `None`) のうち、番号 `index` が指すもの。
///
/// # 契約
/// - 後: -1 は組の数、0 以上は順の組、他の負の数はその番号の絶対値の番号を持つ組、無ければ [`Picked::Out`] @test(tests::an_index_picks_by_order_or_by_id)
#[must_use]
pub fn pick(ids: &[Option<u16>], index: u32) -> Picked {
    let signed = index.cast_signed();
    if signed == -1 {
        return match u32::try_from(ids.len()) {
            Ok(count) => Picked::Count(count),
            Err(_) => Picked::Out,
        };
    }
    if let Ok(at) = usize::try_from(signed) {
        return if at < ids.len() { Picked::Group(at) } else { Picked::Out };
    }
    let Ok(id) = u16::try_from(signed.unsigned_abs()) else { return Picked::Out };
    match ids.iter().position(|each| *each == Some(id)) {
        Some(at) => Picked::Group(at),
        None => Picked::Out,
    }
}

/// 像が一つだけのアイコンの組 (GRPICONDIR) の、像の資源の番号。
///
/// # 契約
/// - 拒む: 像が一つでない組 (どの像を取るかを測っていない) と短い中身は `None`
/// - 後: 像の資源の番号 @test(tests::a_group_of_one_names_its_image)
#[must_use]
pub fn group_image(group: &[u8]) -> Option<u16> {
    if group.get(4..6)? != [1, 0] {
        return None;
    }
    Some(u16::from_le_bytes(group.get(18..20)?.try_into().ok()?))
}

/// アイコンかカーソルのファイル (ICONDIR) の像の数。
///
/// # 契約
/// - 拒む: アイコン (種類 1) でもカーソル (種類 2) でもなければ `None`
/// - 後: 像の数 @test(tests::a_file_counts_its_images)
#[must_use]
pub fn ico_count(file: &[u8]) -> Option<u16> {
    if !matches!(file.get(..4)?, [0, 0, 1 | 2, 0]) {
        return None;
    }
    Some(u16::from_le_bytes(file.get(4..6)?.try_into().ok()?))
}

/// アイコンのファイルから取り出すアイコンの面: 全ての像が 32x32 の白黒なら最初の像の面。
///
/// # 契約
/// - 拒む: 像の無いファイル、他の像のあるファイル (どの像を取るかを測っていない) は `None`
/// - 後: 最初の像の面 @test(tests::a_file_counts_its_images)
#[must_use]
pub fn ico_planes(file: &[u8]) -> Option<Planes> {
    let count = usize::from(ico_count(file)?);
    let mut first = None;
    for at in 0..count {
        let planes = mono_icon(ico_image(file, at)?)?;
        if first.is_none() {
            first = Some(planes);
        }
    }
    first
}

/// アイコンのファイルの `at` 番目の像のバイト。
///
/// # 契約
/// - 拒む: [`ico_count`] の拒むファイル、無い番号、ファイルの外を指す項目は `None`
/// - 後: 像のバイト @test(tests::a_file_counts_its_images)
#[must_use]
pub fn ico_image(file: &[u8], at: usize) -> Option<&[u8]> {
    if at >= usize::from(ico_count(file)?) {
        return None;
    }
    let entry = file.get(at.checked_mul(16)?.checked_add(6)?..)?.get(..16)?;
    let len = usize::try_from(u32::from_le_bytes(entry.get(8..12)?.try_into().ok()?)).ok()?;
    let start = usize::try_from(u32::from_le_bytes(entry.get(12..16)?.try_into().ok()?)).ok()?;
    file.get(start..start.checked_add(len)?)
}

/// 32x32 の白黒の像の、上の行からの AND の面と XOR の面 (行は 4 バイト)。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Planes {
    /// AND の面。
    pub and: Vec<u8>,
    /// XOR の面。
    pub xor: Vec<u8>,
}

impl Planes {
    /// AND の面と XOR の面の組。
    ///
    /// # 契約
    /// - 後: [`Planes::and`] と [`Planes::xor`] @test(tests::a_mono_image_is_read_top_down)
    #[must_use]
    pub fn into_pair(self) -> [Vec<u8>; 2] {
        [self.and, self.xor]
    }
}

/// イメージの中の中身の場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    /// イメージの先頭からの位置。
    pub rva: u32,
    /// バイト数。
    pub size: u32,
}

impl Place {
    /// 基底 `base` に読み込んだイメージでの番地。番地は CPU と同じく回る。
    ///
    /// # 契約
    /// - 後: 基底から位置だけ先 @test(tests::resource_bytes_are_found_by_position)
    #[must_use]
    pub const fn loaded_at(self, base: u32) -> u32 {
        base.wrapping_add(self.rva)
    }

    /// イメージの内容 `contents` の中の中身。
    ///
    /// # 契約
    /// - 拒む: 内容の外に出れば `None`
    /// - 後: そのバイト @test(tests::resource_bytes_are_found_by_position)
    #[must_use]
    pub fn bytes_in(self, contents: &[u8]) -> Option<&[u8]> {
        let start = usize::try_from(self.rva).ok()?;
        contents.get(start..start.checked_add(usize::try_from(self.size).ok()?)?)
    }
}

/// 像の見出し: 大きさ 40、幅 32、高さ 64、面 1、ビット 1、圧縮なし。
const MONO_HEADER: [u8; 20] = [40, 0, 0, 0, 32, 0, 0, 0, 64, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0];
/// 黒と白の色の表。
const BLACK_WHITE: [u8; 8] = [0, 0, 0, 0, 255, 255, 255, 0];

/// 32x32 の黒と白の 1 ビットのアイコンの像 `dib` の面。
///
/// # 契約
/// - 拒む: 他の大きさと色の像 (描いた色を測っていない) は `None`
/// - 後: 下の行からの像の面を上の行からに並べ直したもの @test(tests::a_mono_image_is_read_top_down)
#[must_use]
pub fn mono_icon(dib: &[u8]) -> Option<Planes> {
    if dib.get(..20)? != MONO_HEADER || dib.get(40..48)? != BLACK_WHITE {
        return None;
    }
    let flipped = |plane: &[u8]| plane.rchunks(4).flatten().copied().collect();
    Some(Planes { xor: flipped(dib.get(48..176)?), and: flipped(dib.get(176..304)?) })
}

#[cfg(test)]
mod tests;
