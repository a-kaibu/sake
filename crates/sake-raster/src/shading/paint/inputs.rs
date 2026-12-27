//! 描画の入力の置き方と、シェーダーの組。

use super::*;

/// 描く先の並びの中の、二次元の面。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Slab {
    /// 最初の行の先頭。
    #[save(1)]
    pub offset: usize,
    /// 行の歩幅。
    #[save(2)]
    pub row: usize,
    /// 幅 (画素)。
    #[save(3)]
    pub width: u16,
    /// 高さ (画素)。
    #[save(4)]
    pub height: u16,
}

impl Slab {
    /// 一画素 `size` バイトの行 `y` の、列 `columns` のバイト。
    ///
    /// # 契約
    /// - 後: 面の外なら空 @test(fills_keep_the_masked_bits)
    pub(super) fn line<'a>(&self, bytes: &'a mut [u8], y: usize, columns: Range<usize>, size: usize) -> &'a mut [u8] {
        let start = y.checked_mul(self.row).and_then(|y| self.offset.checked_add(y));
        let place = start.and_then(|start| Some(start.checked_add(columns.start.checked_mul(size)?)?..start.checked_add(columns.end.checked_mul(size)?)?));
        place.and_then(|place| bytes.get_mut(place)).absent_default(Absent::PastEnd)
    }
}

/// 面を一つの画素で塗りつぶす命令。
#[derive(Clone, Debug, Save)]
pub struct Fill {
    /// 塗る面。
    #[save(1)]
    pub surfaces: Vec<Slab>,
    /// 画素のバイト。
    #[save(2)]
    pub pixel: Vec<u8>,
    /// 書くビット。
    #[save(3)]
    pub mask: Vec<u8>,
}

impl Fill {
    /// `bytes` の面を塗りつぶす。
    ///
    /// # 契約
    /// - 後: 覆いが 1 のビットは画素、他は元のまま @test(fills_keep_the_masked_bits)
    pub(super) fn paint(&self, bytes: &mut [u8]) {
        let whole = self.mask.iter().all(|bits| *bits == u8::MAX);
        for surface in &self.surfaces {
            let row = self.pixel.repeat(usize::from(surface.width));
            for y in 0..usize::from(surface.height) {
                let line = surface.line(bytes, y, 0..usize::from(surface.width), self.pixel.len());
                if whole && line.len() == row.len() {
                    line.copy_from_slice(&row);
                } else {
                    for ((old, new), mask) in line.iter_mut().zip(&row).zip(self.mask.iter().cycle()) {
                        *old = (*old & !mask) | (new & mask);
                    }
                }
            }
        }
    }
}

/// 描く先の色の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Pixels {
    /// 赤・緑・青・アルファの 8 ビット。
    #[save(1)]
    Rgba,
    /// 青・緑・赤・アルファの 8 ビット。
    #[save(2)]
    Bgra,
    /// 赤・緑・青・アルファの単精度。
    #[save(3)]
    Singles,
    /// 赤だけの単精度。
    #[save(4)]
    Single,
    /// 四つの半精度。
    #[save(5)]
    Halves,
    /// 赤・緑・青・アルファの 8 ビットの符号の無い整数。
    #[save(6)]
    Uints,
}

impl Pixels {
    /// 一画素のバイト数。
    ///
    /// # 契約
    /// - 後: 並びの一画素の大きさ
    pub(super) const fn size(self) -> usize {
        match self {
            Pixels::Rgba | Pixels::Bgra | Pixels::Single | Pixels::Uints => 4,
            Pixels::Halves => 8,
            Pixels::Singles => 16,
        }
    }
}

/// 頂点の要素の、バイトの読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Field {
    /// 単精度の値の並び。
    #[save(1)]
    Singles(#[save(1)] usize),
    /// 0 から 1 の四つの 8 ビット。
    #[save(2)]
    Bytes,
}

/// 頂点の要素。
#[derive(Clone, Debug, Save)]
pub struct Element {
    /// 入力のレジスタ。
    #[save(1)]
    pub register: usize,
    /// 頂点のバイトの列の番号。
    #[save(2)]
    pub stream: usize,
    /// 頂点の先頭からの位置。
    #[save(3)]
    pub offset: usize,
    /// 読み方。
    #[save(4)]
    pub field: Field,
}

/// 頂点のバイトの列。
#[derive(Clone, Debug, Save)]
pub struct Stream {
    /// 描く命令の一番小さい番号の頂点から始まるバイト。
    #[save(1)]
    pub bytes: Vec<u8>,
    /// 頂点の歩幅。
    #[save(2)]
    pub stride: usize,
}

/// 一つの段のシェーダーと、その読む物。
#[derive(Clone, Debug, Save)]
pub struct Program {
    /// 命令。
    #[save(1)]
    pub(super) code: Rc<Recipe>,
    /// 定数のバッファの口ごとの中身。
    #[save(2)]
    pub(super) constants: Vec<Vec<[u32; PARTS]>>,
}

impl Program {
    /// 命令 `code` と、番号と中身の組 `constants`。
    ///
    /// # 契約
    /// - 後: 組の無い口は 0 を読む @test(a_drawn_square_samples_an_unpainted_target)
    #[must_use]
    pub fn new(code: Rc<Recipe>, constants: Vec<(u32, Vec<[u32; PARTS]>)>) -> Self {
        Program { code, constants: placed(constants) }
    }

    /// 命令と、口ごとの定数。
    ///
    /// # 契約
    /// - 後: [`Program::new`] に渡したもの @test(sake::guests d3d11compute::the_default_host_matches_windows)
    pub(in crate::shading) fn parts(&self) -> (&Recipe, &[Vec<[u32; PARTS]>]) {
        (&self.code, &self.constants)
    }
}

/// 番号と値の組を、番号の位置に置いた並び。
///
/// # 契約
/// - 後: 組の無い番号は既定の値 @test(a_drawn_square_samples_an_unpainted_target)
pub(super) fn placed<T: Default>(pairs: Vec<(u32, T)>) -> Vec<T> {
    let mut made = Vec::new();
    for (slot, value) in pairs {
        let slot = host_len(slot);
        if made.len() <= slot {
            made.resize_with(slot.saturating_add(1), T::default);
        }
        if let Some(place) = made.get_mut(slot) {
            *place = value;
        }
    }
    made
}
