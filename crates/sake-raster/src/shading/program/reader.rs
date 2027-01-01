//! 命令の区画の語を [`Recipe`] に読む。

mod instructions;
mod textures;

mod atomics;

mod words;

use self::words::{read, integer, paired, write, unary, binary};

mod operand;

use self::operand::{Operand, ZERO, LITERAL, thread};

use super::{Binary, Lod, Moved, PARTS, Place, Read, Recipe, Exit, Stage, Step, System, Unary, Value, Write, Binding, Layout, Shared, Source, Space, Atomic};
use sake_num::{Absent, OrAbsent as _, host_len};
mod declared;
use declared::Declared;

/// 命令と引数の入れ子や数の上限を決める、命令の数の上限。
const MOST_STEPS: usize = 65_536;

/// 語を前から読む。
#[derive(Clone, Copy, Debug)]
struct Tokens<'a>(&'a [u32]);

impl<'a> Tokens<'a> {
    /// 次の語。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ `None`
    /// - 後: 次の語
    fn next(&mut self) -> Option<u32> {
        let (&word, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(word)
    }

    /// 次の `count` 語。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ `None`
    /// - 後: その並び
    fn take(&mut self, count: usize) -> Option<Tokens<'a>> {
        let (taken, rest) = self.0.split_at_checked(count)?;
        self.0 = rest;
        Some(Tokens(taken))
    }

    /// 次の語を番号として読む。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ `None`
    /// - 後: 次の語の値
    fn number(&mut self) -> Option<usize> {
        self.next().map(host_len)
    }
}

/// 語 `word` の `at` ビット目から `width` ビットの番号。
///
/// # 契約
/// - 後: 0 から 2^`width` - 1
fn bits(word: u32, at: u32, width: u32) -> usize {
    sake_num::host_len(word.unbounded_shr(at) & 1u32.unbounded_shl(width).wrapping_sub(1))
}

/// 読みかけのシェーダー。
#[derive(Debug)]
struct Reader {
    /// ここまでの答え。
    code: Recipe,
    /// 閉じていない条件と繰り返しの命令の番号。
    open: Vec<usize>,
    /// 読んでいる命令の、テクセルの番地に足すずれ。
    offsets: [i32; 3],
}

/// `word` の `at` 番目のビットからの、2 の補数の 4 ビット。
///
/// # 契約
/// - 後: -8 から 7 @test(sake::guests d3d11fetch::the_default_host_matches_windows)
const fn signed(word: u32, at: u32) -> i32 {
    word.unbounded_shr(at).cast_signed().wrapping_shl(28).wrapping_shr(28)
}

/// 命令の区画の語 `words` を読む。
///
/// # 契約
/// - 拒む: 段の版 4.0 か 4.1 (計算は 5.0) でない、受けない宣言か命令、置き場所が宣言の外、終わりの無い並びなら `None`
/// - 後: 読んだシェーダー。番号で引かない置き場所は全て宣言の中 @test(the_used_shaders_are_read)
#[must_use]
pub fn parse(stage: Stage, words: &[u32]) -> Option<Recipe> {
    let mut rest = Tokens(words);
    let versions: &[u32] = match stage {
        Stage::Vertex | Stage::Pixel => &[0x40, 0x41, 0x50],
        Stage::Compute => &[0x50],
    };
    let version = rest.next()? & 0xFF;
    if !versions.contains(&version) || rest.number()? != rest.0.len().checked_add(2)? {
        return None;
    }
    let code = Recipe {
        stage, steps: Vec::new(), temps: 0, arrays: Vec::new(), inputs: 0, outputs: 0, declared: 0, reads: Vec::new(), holds: Vec::new(), systems: Vec::new(), position: None, table: Vec::new(), buffers: Vec::new(), pickers: Vec::new(), views: Vec::new(), forms: Vec::new(),
        depth: false, discards: false, group: [0; 3], stores: Vec::new(), bindings: Vec::new(), shared: Vec::new(),
    };
    let mut reader = Reader { code, open: Vec::new(), offsets: [0; 3] };
    while let Some(token) = rest.next() {
        // シェーダーの持つ定数の並びだけは、長さが次の語に在る。
        if token & 0x7FF == 53 {
            let mut body = rest.number()?.checked_sub(2).and_then(|count| rest.take(count))?;
            if bits(token, 11, 21) != 3 || !reader.code.table.is_empty() {
                return None;
            }
            while !body.0.is_empty() {
                reader.code.table.push([body.next()?, body.next()?, body.next()?, body.next()?]);
            }
            continue;
        }
        let mut body = bits(token, 24, 7).checked_sub(1).and_then(|count| rest.take(count))?;
        let mut more = token >> 31 != 0;
        reader.offsets = [0; 3];
        while more {
            let extra = body.next()?;
            // ずれは、テクセルを読む命令と標本の命令の持つもの。模型 5 の読む命令の、資源の次元と要素の型の語は読み飛ばす。
            let known = match extra & 0x3F {
                1 if matches!(token & 0x7FF, 45 | 69..=74 | 109 | 126) => {
                    reader.offsets = [9, 13, 17].map(|at| signed(extra, at));
                    true
                }
                1 => extra & 0x001F_FFFF == 1,
                // 模型 5 の翻訳器は、読む命令に資源の次元と要素の型の語を足す。
                2 | 3 => version == 0x50,
                _ => false,
            };
            if !known {
                return None;
            }
            more = extra >> 31 != 0;
        }
        if matches!(token & 0x7FF, 88..=106 | 155..=162) {
            let declared = Declared::read(stage, token, &mut body)?;
            reader.code.declare(declared)?;
        } else {
            reader.step(token, &mut body)?;
            if !body.0.is_empty() || reader.code.steps.len() > MOST_STEPS {
                return None;
            }
        }
    }
    let Reader { code, open, .. } = reader;
    // 計算の段は、1 から 1024 個の糸の数を宣言する。
    let grouped = stage != Stage::Compute || code.group.iter().try_fold(1u32, |threads, size| threads.checked_mul(*size)).is_some_and(|threads| (1..=1024).contains(&threads));
    (open.is_empty() && grouped && code.steps.last() == Some(&Step::Return)).then_some(code)
}
