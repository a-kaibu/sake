//! 動く GIF のコマの重ね方、プロパティ、コマの次元の答え (guest/gdipfrm.golden、gdipfrn、gdipfro)。

use sake_image::Shown;
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// GIF の絵の持ち物。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Animation {
    /// コマの数。
    pub count: u32,
    /// コマごとの、上から順に詰めた 32 ビットの画素。コマが一つなら持たない。
    pub frames: Vec<Vec<u8>>,
    /// プロパティ。番号の順。
    pub items: Vec<Item>,
}

/// 一つのプロパティ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Item {
    /// 番号。
    pub id: u32,
    /// 値の型 (1 はバイト、3 は 16 ビット、4 は 32 ビット)。
    pub kind: u16,
    /// 値のバイト。
    pub value: Vec<u8>,
}

impl Item {
    /// `GdipGetPropertyItemSize` の答え。
    ///
    /// # 契約
    /// - 後: 見出しの 16 と値の長さ。32 ビットに収まらなければ `None` @proptest(sake_gdiplus_rules::frames::tests::an_item_is_a_header_and_its_value)
    #[must_use]
    pub fn size(&self) -> Option<u32> {
        u32::try_from(self.value.len()).ok()?.checked_add(16)
    }

    /// 番地 `at` に置く `PropertyItem` のバイト。値は見出しのすぐ後に置く。
    ///
    /// # 契約
    /// - 後: 番号・長さ・型・値の番地と値 @proptest(sake_gdiplus_rules::frames::tests::an_item_is_a_header_and_its_value)
    #[must_use]
    pub fn bytes(&self, at: u32) -> Option<Vec<u8>> {
        let length = self.size()?.checked_sub(16)?;
        let mut bytes = [self.id, length, u32::from(self.kind), at.wrapping_add(16)].map(u32::to_le_bytes).concat();
        bytes.extend_from_slice(&self.value);
        Some(bytes)
    }
}

/// 画面と絵の並び。
#[derive(Clone, Copy, Debug)]
pub struct Canvas<'a> {
    /// 幅と高さ。
    pub size: (u32, u32),
    /// 何も描いていない所の色 (ARGB)。
    pub ground: u32,
    /// 重ねる絵。
    pub layers: &'a [Layer],
}

/// 重ねる一つの絵。
#[derive(Clone, Debug)]
pub struct Layer {
    /// 置き場所と扱い。
    pub shown: Shown,
    /// 幅。
    pub width: u32,
    /// 上の行から順の色の番目。
    pub rows: Vec<Vec<u8>>,
    /// 色の表 (ARGB)。
    pub colors: Vec<u32>,
}

/// 絵を順に重ねた、絵ごとの画面の画素 (青・緑・赤・不透明度)。
///
/// # 契約
/// - 拒む: 画面からはみ出す絵、色の表の外の番目、4 以上の始末の番号は `None` @proptest(sake_gdiplus_rules::frames::tests::composing_stays_on_the_screen)
/// - 後: 透明な番目は下の絵のまま。始末の番号 2 はその絵の長方形を下地の色にし、3 は描く前に戻す @test(sake::guests gdipfrm::the_default_host_matches_windows) @test(sake::guests gdipfrn::the_default_host_matches_windows)
#[must_use]
pub fn compose(canvas: Canvas<'_>) -> Option<Vec<Vec<u8>>> {
    let (width, height) = canvas.size;
    let pixels = sake_num::host_len(width.checked_mul(height)?);
    let mut screen = vec![canvas.ground; pixels];
    let mut frames = Vec::with_capacity(canvas.layers.len());
    for layer in canvas.layers {
        let shown = layer.shown;
        let (left, top) = (u32::from(shown.left), u32::from(shown.top));
        let tall = u32::try_from(layer.rows.len()).ok()?;
        if shown.disposal > 3 || left.checked_add(layer.width)? > width || top.checked_add(tall)? > height {
            return None;
        }
        let before = (shown.disposal == 3).then(|| screen.clone());
        let places = |y: u32| sake_num::host_len(top.wrapping_add(y).wrapping_mul(width).wrapping_add(left));
        for (y, row) in (0..tall).zip(&layer.rows) {
            let line = screen.get_mut(places(y)..)?;
            for (pixel, &index) in line.iter_mut().zip(row).take(sake_num::host_len(layer.width)) {
                if shown.clear != Some(index) {
                    *pixel = *layer.colors.get(usize::from(index))?;
                }
            }
        }
        frames.push(screen.iter().flat_map(|color| color.to_le_bytes()).collect());
        if shown.disposal == 2 {
            for y in 0..tall {
                screen.get_mut(places(y)..)?.iter_mut().take(sake_num::host_len(layer.width)).for_each(|pixel| *pixel = canvas.ground);
            }
        } else if let Some(before) = before {
            screen = before;
        }
    }
    Some(frames)
}

/// プロパティの元になる GIF の値。
#[derive(Clone, Copy, Debug)]
pub struct Header<'a> {
    /// 絵ごとの置き場所と扱い。
    pub shown: &'a [Shown],
    /// 繰り返しの回数。繰り返しの拡張が無ければ `None`。
    pub loops: Option<u16>,
    /// 全体の色の表 (ARGB) と背景の番目。
    pub global: Option<(&'a [u32], u8)>,
}

/// GIF のプロパティ。
///
/// # 契約
/// - 後: 待つ時間、繰り返しの回数 (拡張が無ければ 1)、全体の色の表と背景の番目、初めの絵の透明な番目。無い物は並べない @proptest(sake_gdiplus_rules::frames::tests::items_are_in_order)
#[must_use]
pub fn items(header: Header<'_>) -> Vec<Item> {
    let delays = header.shown.iter().flat_map(|shown| u32::from(shown.delay).to_le_bytes()).collect();
    let mut items = vec![Item { id: 0x5100, kind: 4, value: delays }, Item { id: 0x5101, kind: 3, value: header.loops.absent(Absent::Omitted, 1).to_le_bytes().to_vec() }];
    if let Some((colors, background)) = header.global {
        let value = colors.iter().flat_map(|color| {
            let [blue, green, red, _] = color.to_le_bytes();
            [red, green, blue]
        });
        items.push(Item { id: 0x5102, kind: 1, value: value.collect() });
        items.push(Item { id: 0x5103, kind: 1, value: vec![background] });
    }
    if let Some(clear) = header.shown.first().and_then(|shown| shown.clear) {
        items.push(Item { id: 0x5104, kind: 1, value: vec![clear] });
    }
    items
}

/// コマを数える次元。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dimension {
    /// 時間。
    Time,
    /// ページ。
    Page,
}

const TIME: [u32; 4] = [0x6aed_bd6d, 0x418a_3fb5, 0x457f_a683, 0x72c8_9d22];
const PAGE: [u32; 4] = [0x7462_dc86, 0x4c7e_6180, 0x73ee_3f8e, 0x83a4_a733];

impl Dimension {
    /// GUID の 4 語 `words` の次元。時間とページの他は `None`。
    ///
    /// # 契約
    /// - 後: [`Dimension::words`] の逆 @proptest(sake_gdiplus_rules::frames::tests::a_dimension_round_trips)
    #[must_use]
    pub fn of(words: [u32; 4]) -> Option<Dimension> {
        [Dimension::Time, Dimension::Page].into_iter().find(|dimension| dimension.words() == words)
    }

    /// 次元の GUID の 4 語。
    ///
    /// # 契約
    /// - 後: Windows の値 @proptest(sake_gdiplus_rules::frames::tests::a_dimension_round_trips)
    #[must_use]
    pub const fn words(self) -> [u32; 4] {
        match self {
            Dimension::Time => TIME,
            Dimension::Page => PAGE,
        }
    }
}

/// コマの持ち方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// 読んだのでない絵。
    Memory,
    /// BMP・JPEG・PNG のファイルから読んだ絵。
    Still,
    /// コマの数を持つ GIF。
    Gif(u32),
}

/// コマを数える答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Count {
    /// 数。
    Frames(u32),
    /// Win32Error で、出力先は変えない。
    Untouched,
    /// Win32Error で、出力先に 0 を書く。
    Zeroed,
}

/// コマを選ぶ答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selected {
    /// Ok で何も変えない。
    Kept,
    /// Ok で、この番目のコマにする。
    Frame(u32),
    /// Win32Error。
    Failed,
    /// 測っていない。
    Unmeasured,
}

impl Origin {
    /// 並べる次元。
    ///
    /// # 契約
    /// - 後: GIF は時間、他はページ @proptest(sake_gdiplus_rules::frames::tests::each_origin_counts_its_own_dimension)
    #[must_use]
    pub const fn dimension(self) -> Dimension {
        match self {
            Origin::Gif(_) => Dimension::Time,
            Origin::Memory | Origin::Still => Dimension::Page,
        }
    }

    /// `GdipImageGetFrameCount` の答え。
    ///
    /// # 契約
    /// - 後: 並べる次元はコマの数。メモリの絵はどちらの次元も 1 @proptest(sake_gdiplus_rules::frames::tests::each_origin_counts_its_own_dimension)
    #[must_use]
    pub const fn count(self, dimension: Dimension) -> Count {
        match (self, dimension) {
            (Origin::Memory, Dimension::Time | Dimension::Page) | (Origin::Still, Dimension::Page) => Count::Frames(1),
            (Origin::Still, Dimension::Time) => Count::Untouched,
            (Origin::Gif(count), Dimension::Time) => Count::Frames(count),
            (Origin::Gif(_), Dimension::Page) => Count::Zeroed,
        }
    }

    /// `GdipImageSelectActiveFrame` の答え。コマが一つの GIF は選んでも画素を変えない。
    ///
    /// # 契約
    /// - 後: GIF の時間のコマの数より小さい番目はそのコマ @proptest(sake_gdiplus_rules::frames::tests::each_origin_counts_its_own_dimension)
    #[must_use]
    pub const fn select(self, dimension: Dimension, index: u32) -> Selected {
        match (self, dimension) {
            (Origin::Gif(count), Dimension::Time) if index < count => {
                if count == 1 {
                    Selected::Kept
                } else {
                    Selected::Frame(index)
                }
            }
            (Origin::Gif(_), Dimension::Time | Dimension::Page) => Selected::Failed,
            (Origin::Memory, Dimension::Time | Dimension::Page) if index <= 1 => Selected::Kept,
            (Origin::Still, Dimension::Page | Dimension::Time) if index == 0 => Selected::Kept,
            (Origin::Still, Dimension::Page) if index == 1 => Selected::Failed,
            (Origin::Memory | Origin::Still, Dimension::Time | Dimension::Page) => Selected::Unmeasured,
        }
    }
}

#[cfg(test)]
mod tests;
