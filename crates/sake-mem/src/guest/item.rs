//! 隙間なく並ぶ要素の番地。

use super::Va;

/// 隙間なく並ぶ要素の、どれか一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    /// 初めからの番号。
    pub index: u32,
    /// 要素一つのバイトの数。
    pub size: u32,
}

impl Va {
    /// ここから並ぶ要素の一つの番地。アドレス空間の終わりを越えたら先頭へ回る (CPU の計算と同じ)。
    ///
    /// # 契約
    /// - 後: 番号と大きさの積だけ先 (2^32 で割った余り) @test(items_lie_one_after_another)
    #[must_use]
    pub const fn item(self, Item { index, size }: Item) -> Va {
        Va(self.0.wrapping_add(index.wrapping_mul(size)))
    }
}
