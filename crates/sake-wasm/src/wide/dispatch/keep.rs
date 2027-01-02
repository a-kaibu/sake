//! 翻訳の結果を、実行をまたいで使い回すためのバイト列。置き場所はホストが決める。
//!
//! 別の翻訳器 (ビルド、CPU、翻訳の形、メモリへの経路、積和の丸め方) が作ったバイト列は読まない。読んだブロックは、
//! 境界と、翻訳したときの頁の全体の内容が同じメモリでだけ呼ぶ ([`crate::shelf`])。

use std::sync::Arc;

use sake_isa::{Addr64, Gate};
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_ssa::Rounding;

use super::{Arch, Content, Engine, WideTranslator};
use crate::abi::Span;
use crate::shelf::{Image, PAGE_LEN, Record};

/// ブロックの形が、不正確の印の仮定によるか。どの形も、仮定と違う状態では抜けるので正しく動く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// 印によらない。
    Any,
    /// 印が立っていないと仮定した形 (立っていれば丸めるたびに抜ける)。
    Exact,
    /// 印が立っていると仮定した形 (立っていなければ抜ける)。
    Rounded,
}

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

#[derive(Save)]
struct Saved {
    translator: Vec<u8>,
    pages: Vec<Vec<u8>>,
    blocks: Vec<SavedBlock>,
}

#[derive(Save)]
struct SavedBlock {
    entry: u64,
    start: u64,
    bytes: u32,
    exact: bool,
    gate: Option<(u64, u64)>,
    pages: Vec<u32>,
    wasm: Vec<u8>,
}

impl<I: Arch, E: Engine<I>> WideTranslator<I, E, E::Module> {
    /// 翻訳が同じになる翻訳器を見分ける印。
    fn translator(&mut self, build: Build) -> Vec<u8> {
        let shape = (core::any::type_name::<I>(), self.profile, self.memory_path, self.shelf.engine.multiply_add());
        let mut name = build.0.to_vec();
        name.extend_from_slice(format!("{shape:?}").as_bytes());
        name
    }

    /// 持っている翻訳のバイト列。不正確の印が立っていると仮定した形は、立っていない実行で抜けるだけなので含めない。
    ///
    /// # 契約
    /// - 後: 置き場を空にして置き場の外へ移し、[`WideTranslator::recall`] が読めるバイト列。命令のバイトは合わせて置き場の上限まで @test(saved_blocks_are_not_translated_again)
    pub fn keep(&mut self, build: Build) -> Vec<u8> {
        let translator = self.translator(build);
        let most = self.shelf.blocks.limits().bytes;
        let mut held = 0usize;
        let mut known: BTreeMap<Arc<[u8]>, u32> = BTreeMap::new();
        let mut pages = Vec::new();
        let mut blocks = Vec::new();
        self.shelf.each(|content, gate, image| {
            let total = held.saturating_add(content.wasm.len());
            if content.form == Form::Rounded || total > most {
                return;
            }
            let mut indices = Vec::new();
            for page in image.pages() {
                let next = u32::try_from(pages.len()).ok();
                let Some(next) = next else { return };
                let index = *known.entry(Arc::clone(page)).or_insert_with(|| {
                    pages.push(page.to_vec());
                    next
                });
                indices.push(index);
            }
            held = total;
            blocks.push(SavedBlock {
                entry: content.entry.get(),
                start: content.span.start.get(),
                bytes: content.span.bytes,
                exact: content.form == Form::Exact,
                gate: gate.map(|gate| (gate.first.get(), gate.last.get())),
                pages: indices,
                wasm: content.wasm.clone(),
            });
        });
        sake_save::write(&Saved { translator, pages, blocks })
    }

    /// [`WideTranslator::keep`] のバイト列のブロックを持つ。module は入口へ入るときに読み込む。
    ///
    /// # 契約
    /// - 拒む: 形が違えば `Malformed`、別の翻訳器のものなら `OtherTranslator`。どちらも何も変えない
    /// - 後: 保存したブロックを持ち、境界と頁の内容が同じ入口では翻訳せずに使う @test(saved_blocks_are_not_translated_again) @test(saved_blocks_of_another_translator_are_refused)
    pub fn recall(&mut self, build: Build, bytes: &[u8]) -> Result<(), Refused> {
        let Saved { translator, pages, blocks } = sake_save::read(bytes).map_err(|_| Refused::Malformed)?;
        if translator != self.translator(build) {
            return Err(Refused::OtherTranslator);
        }
        let mut shared: Vec<Arc<[u8]>> = Vec::new();
        for page in pages {
            if page.len() != PAGE_LEN {
                return Err(Refused::Malformed);
            }
            shared.push(Arc::from(page));
        }
        let mut records = Vec::new();
        // 印が立っていないと仮定した形は、印が立っていると分かった翻訳器では抜けるだけになる。
        let settled = self.rounding != Rounding::Exact;
        for block in blocks.into_iter().filter(|block| !(block.exact && settled)) {
            let mut image = Vec::new();
            for index in block.pages {
                let page = usize::try_from(index).ok().and_then(|index| shared.get(index));
                image.push(Arc::clone(page.ok_or(Refused::Malformed)?));
            }
            let form = if block.exact { Form::Exact } else { Form::Any };
            let content = Content { entry: Addr64::new(block.entry), span: Span { start: Addr64::new(block.start), bytes: block.bytes }, wasm: block.wasm, form };
            let gate = block.gate.map(|(first, last)| Gate { first: Addr64::new(first), last: Addr64::new(last) });
            records.push(Record { content, gate, image: Image::of(image) });
        }
        self.shelf.stored.add(records);
        Ok(())
    }
}
