//! 幾つかのブロックの module を一つの module にまとめる。
//!
//! V8 の `WebAssembly.Module`・`Instance` は、中身の大きさによらない固定費 (機械語の置き場・飛び先の表・import の
//! 結び付け) が一つの module に数十マイクロ秒かかる。ブロックごとに module を作ると、新しいゲームを初めて
//! 動かしたときの読み込みの半分ほどがこの固定費だった。同じ頭 (型・import) のブロックをまとめて一つの module の
//! 別々の関数にすると、固定費を分け合える (docs/measurements.md「ブロックをまとめて読み込む」)。
//!
//! まとめた module の関数 `i` は [`export_name`] の名前で export する。一つだけなら元の module と同じバイト列。

use crate::body::unsigned;

/// 型・import・関数・export・code の section の番号 (ブロックの module はこの順にこれだけを持つ)。
const TYPES: u8 = 1;
const IMPORTS: u8 = 2;
const FUNCTIONS: u8 = 3;
const EXPORTS: u8 = 7;
const CODE: u8 = 10;
/// module の頭 (`\0asm` と版の番号)。
const MAGIC: [u8; 8] = *b"\0asm\x01\0\0\0";
/// export の種類: 関数。
const FUNC_EXPORT: u8 = 0;

/// まとめた module と、その関数の数 (篩型の不変条件で 1 以上)。
#[derive(Debug, PartialEq, Eq)]
#[flux_rs::refined_by(n: int)]
#[flux_rs::invariant(1 <= n)]
pub struct Batch {
    bytes: Vec<u8>,
    #[flux_rs::field(usize[n])]
    count: usize,
}

/// まとめた module の関数 `index` を export する名前 (先頭は一つだけの module と同じ `run`)。
///
/// # 契約
/// - 後: 先頭 (0) は `run`、他は `run` に番号を続けた名前 (どれも違う) @test(a_batch_exports_each_block_under_its_own_name)
#[must_use]
pub fn export_name(index: usize) -> String {
    if index == 0 { "run".to_owned() } else { format!("run{index}") }
}

impl Batch {
    /// 同じ頭 (型・import の section と関数 `chain`) を持つブロックの module `modules` を、その順の関数を持つ一つの module にまとめる。
    ///
    /// # 契約
    /// - 拒む: 空、どれかがブロックの module の形 (型・import・関数二つ・export 一つ・code 二つ) でない、頭か関数の型が違えば `None`
    /// - 後: 型と import の section と関数 `chain` は同じ、`chain` の後の関数 `i` は `modules[i]` の本体 (局所変数の宣言を含む) で export_name(i) の名前で export する module。一つだけなら元のバイト列と同じ @test(one_block_batches_to_its_own_module) @test(a_batch_runs_each_block_like_its_own_module) @test(blocks_with_other_heads_do_not_batch) @test(every_part_of_the_head_must_match_to_batch)
    #[must_use]
    pub fn of(modules: &[&[u8]]) -> Option<Batch> {
        let parts: Vec<Parts<'_>> = modules.iter().map(|module| Parts::of(module)).collect::<Option<_>>()?;
        let first = parts.first()?;
        if parts.iter().any(|part| part.types != first.types || part.imports != first.imports || part.ty != first.ty || part.run != first.run || part.follow_ty != first.follow_ty || part.follow != first.follow) {
            return None;
        }
        let count = parts.len();
        if count == 0 {
            return None;
        }
        // 関数・export・コードの節は、どれも要素の数で始まる。
        let [mut functions, mut exports] = [(); 2].map(|()| Vec::new());
        let elements = u64::try_from(count).ok()?;
        // 関数は、全てのブロックが分け合う `chain` と、ブロックごとの `run`。
        let defined = elements.checked_add(1)?;
        unsigned(&mut functions, defined);
        let count_len = functions.len();
        unsigned(&mut exports, elements);
        unsigned(&mut functions, first.follow_ty);
        for index in 0..count {
            unsigned(&mut functions, first.ty);
            let name = export_name(index);
            unsigned(&mut exports, u64::try_from(name.len()).ok()?);
            exports.extend_from_slice(name.as_bytes());
            exports.push(FUNC_EXPORT);
            unsigned(&mut exports, first.run.checked_add(u64::try_from(index).ok()?)?);
        }
        let mut bytes = Vec::with_capacity(modules.iter().map(|module| module.len()).sum());
        bytes.extend_from_slice(&MAGIC);
        for (id, body) in [(TYPES, first.types), (IMPORTS, first.imports), (FUNCTIONS, &functions), (EXPORTS, &exports)] {
            bytes.push(id);
            unsigned(&mut bytes, u64::try_from(body.len()).ok()?);
            bytes.extend_from_slice(body);
        }
        // The code section has the same element-count prefix as the
        // function section. Its size is that prefix plus all validated
        // function bodies, which can be copied directly into the module.
        let code_len = parts.iter().try_fold(count_len.checked_add(first.follow.len())?, |size, part| size.checked_add(part.body.len()))?;
        bytes.push(CODE);
        unsigned(&mut bytes, u64::try_from(code_len).ok()?);
        unsigned(&mut bytes, defined);
        bytes.extend_from_slice(first.follow);
        for part in &parts {
            bytes.extend_from_slice(part.body);
        }
        Some(Batch { bytes, count })
    }

    /// ブロックの module `module` の頭。頭が同じ module だけをまとめられる。
    ///
    /// # 契約
    /// - 拒む: ブロックの module の形でなければ `None`
    /// - 後: 型と import の section、関数の型と番号が同じ module にだけ同じ値 @test(saved_narrow_blocks_keep_their_vector_and_float_state)
    pub(crate) fn head(module: &[u8]) -> Option<Vec<u8>> {
        let Parts { types, imports, ty, run, .. } = Parts::of(module)?;
        let mut head = Vec::new();
        for section in [types, imports] {
            unsigned(&mut head, u64::try_from(section.len()).ok()?);
            head.extend_from_slice(section);
        }
        unsigned(&mut head, ty);
        unsigned(&mut head, run);
        Some(head)
    }

    /// まとめた module のバイト列。
    ///
    /// # 契約
    /// - 後: まとめた module のバイト列 @test(a_batch_runs_each_block_like_its_own_module)
    #[must_use]
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// まとめた関数 (ブロック) の数。
    ///
    /// # 契約
    /// - 後: まとめた関数の数 (1 以上) @test(a_batch_runs_each_block_like_its_own_module)
    #[must_use]
    #[flux_rs::sig(fn(&Batch) -> usize{v: v >= 1})]
    pub const fn count(&self) -> usize {
        self.count
    }
}

/// ブロックの module の、まとめるのに使う部分。
struct Parts<'a> {
    /// 型の section の中身。
    types: &'a [u8],
    /// import の section の中身。
    imports: &'a [u8],
    /// 関数 `run` の型の番号。
    ty: u64,
    /// 関数 `run` の番号 (import した関数と `chain` の数)。
    run: u64,
    /// 関数 `chain` の型の番号。
    follow_ty: u64,
    /// code section の関数 `chain` (大きさと、局所変数の宣言と本体)。
    follow: &'a [u8],
    /// code section の一つの関数 (大きさと、局所変数の宣言と本体)。
    body: &'a [u8],
}

impl<'a> Parts<'a> {
    /// ブロックの module `module` を分ける。
    ///
    /// # 契約
    /// - 拒む: 型・import・関数二つ・export 一つ (関数)・code 二つの section をこの順に持つ module でなければ `None` @test(modules_with_extra_bytes_or_other_exports_do_not_batch)
    /// - 後: 型と import の section の中身、二つの関数の型の番号、export した関数の番号、code section の二つの関数 @test(one_block_batches_to_its_own_module)
    fn of(module: &'a [u8]) -> Option<Parts<'a>> {
        let mut sections = Reader(module.strip_prefix(&MAGIC)?);
        let types = sections.section(TYPES)?;
        let imports = sections.section(IMPORTS)?;
        let mut functions = Reader(sections.section(FUNCTIONS)?);
        let mut exports = Reader(sections.section(EXPORTS)?);
        let mut code = Reader(sections.section(CODE)?);
        if !sections.0.is_empty() || functions.unsigned()? != 2 || exports.unsigned()? != 1 || code.unsigned()? != 2 {
            return None;
        }
        let follow_ty = functions.unsigned()?;
        let ty = functions.unsigned()?;
        let name = usize::try_from(exports.unsigned()?).ok()?;
        exports.0 = exports.0.get(name..)?;
        let (&kind, after) = exports.0.split_first()?;
        exports.0 = after;
        let run = exports.unsigned()?;
        let functions_done = functions.0.is_empty() && exports.0.is_empty() && kind == FUNC_EXPORT;
        let entries = code.0;
        let size = usize::try_from(code.unsigned()?).ok()?;
        code.0 = code.0.get(size..)?;
        let follow = entries.get(..entries.len().checked_sub(code.0.len())?)?;
        functions_done.then_some(Parts { types, imports, ty, run, follow_ty, follow, body: code.0 })
    }
}

/// バイト列の先頭から読む。
struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    /// 番号が `id` の section の中身を読む。
    ///
    /// # 契約
    /// - 拒む: 次の section の番号が `id` でないか、大きさの分のバイトが無ければ `None` @test(modules_with_extra_bytes_or_other_exports_do_not_batch)
    /// - 後: section の中身。読んだ section を進める @test(one_block_batches_to_its_own_module)
    #[flux_rs::sig(fn(&mut Self, id: u8) -> Option<&[u8]>)]
    fn section(&mut self, id: u8) -> Option<&'a [u8]> {
        let (&found, after) = self.0.split_first()?;
        self.0 = after;
        let len = usize::try_from(self.unsigned()?).ok()?;
        let (body, rest) = self.0.split_at_checked(len)?;
        self.0 = rest;
        (found == id).then_some(body)
    }

    /// LEB128 の符号なしの数を読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終わるか 64 ビットに収まらなければ `None`
    /// - 後: 先頭の LEB128 の数。読んだバイトを進める @test(one_block_batches_to_its_own_module)
    #[flux_rs::sig(fn(&mut Self) -> Option<u64>)]
    fn unsigned(&mut self) -> Option<u64> {
        let mut value = 0u64;
        for shift in (0u32..64).step_by(7) {
            let (&byte, rest) = self.0.split_first()?;
            self.0 = rest;
            value |= u64::from(byte & 0x7F).checked_shl(shift)?;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
        None
    }
}
