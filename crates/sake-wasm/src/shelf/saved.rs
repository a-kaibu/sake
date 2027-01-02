//! 翻訳の結果を、実行をまたいで使い回すためのバイト列。置き場所はホストが決める。
//!
//! 別の翻訳器 (ビルド、CPU、翻訳の形など) が作ったバイト列は読まない。読んだブロックは置き場の外を通るので、境界と、
//! 翻訳したときの当てにした状態と頁の全体の内容が同じメモリでだけ呼ぶ。

use std::sync::Arc;

use sake_isa::{Address, Gate};
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::parked::{Image, PAGE_LEN};
use super::stored::Record;
use super::{Linked, Loader, PageOf, Placed, Shelf};

/// 翻訳器を作ったビルドの印 (ホストが翻訳器の Wasm のバイト列の SHA-256 を渡す)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Build(pub [u8; 32]);

/// 保存を読まない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 保存の形をしていない。
    Malformed,
    /// 別の翻訳器の保存。
    OtherTranslator,
}

/// 保存できるブロックの中身。
pub(crate) trait Keep<A>: Placed<A> + Sized {
    /// 保存する形。
    type Form: Save;
    /// 保存する形 (保存しないブロックは `None`)。
    ///
    /// # 契約
    /// - 後: 読み戻すと同じ中身になる形 @test(saved_blocks_are_not_translated_again)
    fn form(&self) -> Option<Self::Form>;
    /// [`Keep::form`] の逆。
    ///
    /// # 契約
    /// - 後: `form` を作った中身 @test(saved_blocks_are_not_translated_again)
    fn restore(form: Self::Form) -> Self;
}

#[derive(Save)]
struct Saved<F> {
    translator: Vec<u8>,
    pages: Vec<Vec<u8>>,
    blocks: Vec<SavedBlock<F>>,
}

#[derive(Save)]
struct SavedBlock<F> {
    gate: Option<(u64, u64)>,
    pages: Vec<u32>,
    content: F,
}

/// 翻訳器の名前: ビルドの印と、生成するコードを決めるもの `shape`。
fn name(build: Build, shape: &str) -> Vec<u8> {
    let mut name = build.0.to_vec();
    name.extend_from_slice(shape.as_bytes());
    name
}

fn number<A: Address>(address: A) -> u64 {
    address.since(A::default())
}

fn address<A: Address>(number: u64) -> A {
    A::default().plus(number)
}

/// 頁の内容を一度ずつ書く表。
#[derive(Default)]
struct Table {
    known: BTreeMap<Arc<[u8]>, u32>,
    pages: Vec<Vec<u8>>,
}

impl Table {
    /// `image` の頁の、表の中の番号。
    fn indices(&mut self, image: &Image) -> Option<Vec<u32>> {
        let mut indices = Vec::new();
        for page in image.pages() {
            let next = u32::try_from(self.pages.len()).ok()?;
            let index = *self.known.entry(Arc::clone(page)).or_insert(next);
            if index == next {
                self.pages.push(page.to_vec());
            }
            indices.push(index);
        }
        Some(indices)
    }
}

/// 表の頁を、分け合える内容にする。
fn shared(pages: Vec<Vec<u8>>) -> Result<Vec<Arc<[u8]>>, Refused> {
    let mut shared = Vec::new();
    for page in pages {
        if page.len() != PAGE_LEN {
            return Err(Refused::Malformed);
        }
        shared.push(Arc::from(page));
    }
    Ok(shared)
}

/// `indices` の頁の内容。
fn image(shared: &[Arc<[u8]>], indices: &[u32]) -> Result<Image, Refused> {
    let mut pages = Vec::new();
    for index in indices {
        let page = usize::try_from(*index).ok().and_then(|index| shared.get(index));
        pages.push(Arc::clone(page.ok_or(Refused::Malformed)?));
    }
    Ok(Image::of(pages))
}

impl<E: Loader<A, Module = M>, M, A: Linked, P: PageOf<A>, T: Keep<A>> Shelf<E, M, A, P, T> {
    /// 持っている翻訳のバイト列。
    ///
    /// # 契約
    /// - 後: 置き場を空にして置き場の外へ移し、[`Shelf::restore`] が同じ `shape` で読めるバイト列。命令のバイトは合わせて置き場の上限まで @test(saved_blocks_are_not_translated_again)
    pub(crate) fn save(&mut self, build: Build, shape: &str) -> Vec<u8> {
        let most = self.blocks.limits().bytes;
        let mut held = 0usize;
        let mut table = Table::default();
        let mut blocks = Vec::new();
        self.each(|content, gate, image| {
            let total = held.saturating_add(content.wasm().len());
            if total > most {
                return;
            }
            let Some(form) = content.form() else { return };
            let Some(pages) = table.indices(image) else { return };
            held = total;
            let gate = gate.map(|gate| (number(gate.first), number(gate.last)));
            blocks.push(SavedBlock { gate, pages, content: form });
        });
        sake_save::write(&Saved { translator: name(build, shape), pages: table.pages, blocks })
    }

    /// [`Shelf::save`] のバイト列のブロックのうち、`wanted` が選ぶものを持つ。module は入口へ入るときに読み込む。
    ///
    /// # 契約
    /// - 拒む: 形が違えば `Malformed`、別のビルドか `shape` のものなら `OtherTranslator`。どちらも何も変えない
    /// - 後: 選んだブロックを持つ @test(saved_blocks_are_not_translated_again) @test(saved_blocks_of_another_translator_are_refused)
    pub(crate) fn restore(&mut self, build: Build, shape: &str, bytes: &[u8], mut wanted: impl FnMut(&T) -> bool) -> Result<(), Refused> {
        let Saved { translator, pages, blocks } = sake_save::read::<Saved<T::Form>>(bytes).map_err(|_| Refused::Malformed)?;
        if translator != name(build, shape) {
            return Err(Refused::OtherTranslator);
        }
        let shared = shared(pages)?;
        let mut records = Vec::new();
        for block in blocks {
            let content = T::restore(block.content);
            if !wanted(&content) {
                continue;
            }
            let image = image(&shared, &block.pages)?;
            let gate = block.gate.map(|(first, last)| Gate { first: address(first), last: address(last) });
            records.push(Record { content, gate, image });
        }
        self.stored.add(records);
        Ok(())
    }
}
