//! 宣言の文。

use sake_num::{Absent, OrAbsent as _};

use super::instruction::Extras;
use super::names;
use super::numbers::{decimal, single};
use super::opcodes::{Numbers, Opcode};
use super::operand::Operand;
use super::text::{OPCODE, Text};
use super::code::Code;
use super::{Look, Stop};
mod arguments;
use arguments::{topology, primitive};

/// 宣言の後ろに付く、読み書きの仕方の印: 頭の語のビットの位置と字。
const ACCESS: [(u32, &str); 3] = [(16, "_glc"), (23, "_opc"), (17, "_rov")];
/// 全体の旗: 頭の語のビットの位置と名前 (書く順)。
const GLOBAL_FLAGS: [(u32, &str); 9] = [
    (11, "refactoringAllowed"),
    (12, "enableDoublePrecisionFloatOps"),
    (14, "enableRawAndStructuredBuffers"),
    (13, "forceEarlyDepthStencil"),
    (15, "skipOptimization"),
    (16, "enableMinimumPrecision"),
    (17, "enable11_1DoubleExtensions"),
    (18, "enable11_1ShaderExtensions"),
    (19, "allResourcesBound"),
];

/// 宣言の途中の文を書くもの。
struct Writer<'a, 'b> {
    /// 引数の語。
    words: &'a mut Code<'b>,
    /// 書く先。
    text: &'a mut Text,
    /// 書き方。
    look: Look,
    /// 頭の語。
    token: u32,
}

impl Writer<'_, '_> {
    /// 次の引数をそのまま書く。
    ///
    /// # 契約
    /// - 拒む: 引数を読めなければその [`Stop`]
    /// - 後: 引数の文 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn operand(&mut self) -> Result<(), Stop> {
        Operand::read(self.words)?.write(self.text, self.look, Numbers::Float, None)
    }

    /// 次の語を 10 進で書く。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ [`Stop::Strange`]
    /// - 後: 符号の付いた 10 進 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読んで書く
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn decimal(&mut self) -> Result<(), Stop> {
        let word = self.words.next()?;
        self.text.push(&decimal(word));
        Ok(())
    }

    /// 次の語を符号の無い 10 進で書く。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ [`Stop::Strange`]
    /// - 後: 符号の無い 10 進 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読んで書く
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn size(&mut self) -> Result<(), Stop> {
        let word = self.words.next()?;
        self.text.push(&word.to_string());
        Ok(())
    }

    /// `prefix` の付いた番号の並びを書く。番号の数は次の語。
    ///
    /// # 契約
    /// - 拒む: 語が足りなければ [`Stop::Strange`]
    /// - 後: ` = {` と `}` の間に `, ` で区切った番号。命令の長さを越える番号は 0 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読んで書く
    #[flux_rs::spec(fn(&mut Self, &str, u32) -> Result<(), Stop>)]
    fn list(&mut self, prefix: &str, count: u32) -> Result<(), Stop> {
        let numbers: Vec<String> = self.words.take(count)?.into_iter().map(|number| format!("{prefix}{number}")).collect();
        self.text.push(&format!(" = {{{}}}", numbers.join(", ")));
        Ok(())
    }

    /// 資源の範囲のレジスタを書き、後で書く場所の番号の要否を答える。
    ///
    /// # 契約
    /// - 拒む: 引数を読めなければその [`Stop`]。5.1 の版で番号が 3 つでなければ [`Stop::Strange`]
    /// - 後: 5.1 の版なら `名前番号[始まり:終わり]` (終わりが無ければ `*`)、他は引数のまま @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self, &str) -> Result<(), Stop>)]
    fn range(&mut self, name: &str) -> Result<(), Stop> {
        if !self.look.ranged {
            return self.operand();
        }
        let operand = Operand::read(self.words)?;
        let Some([number, first, last]) = operand.fixed().as_deref().and_then(<[u32]>::first_chunk::<3>).copied() else { return Err(Stop::Strange) };
        let last = if last == u32::MAX { "*".to_owned() } else { decimal(last) };
        self.text.push(&format!("{name}{}[{}:{last}]", decimal(number), decimal(first)));
        Ok(())
    }

    /// 5.1 の版なら、場所の番号を書く。
    ///
    /// # 契約
    /// - 拒む: 語が無ければ [`Stop::Strange`]
    /// - 後: `, space=番号`。他の版では何も読まず書かない @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読んで書く
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Stop>)]
    fn space(&mut self) -> Result<(), Stop> {
        if self.look.ranged {
            self.text.push(", space=");
            self.decimal()?;
        }
        Ok(())
    }

    /// 読み書きの仕方の印を書く。
    ///
    /// # 契約
    /// - 後: 立っているビットの [`ACCESS`] の字 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    fn access(&mut self) {
        for (bit, name) in ACCESS {
            if self.token >> bit & 1 != 0 {
                self.text.mark(OPCODE, name);
            }
        }
    }

    /// 型のある資源の宣言の、名前の後ろを書く。
    ///
    /// # 契約
    /// - 拒む: 引数を読めなければその [`Stop`]
    /// - 後: 次元、読むだけの資源なら標本の数、書ける資源なら読み書きの仕方、要素の型、レジスタの範囲、場所の順 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 途中まで読む
    #[flux_rs::spec(fn(&mut Self, bool) -> Result<(), Stop>)]
    fn typed(&mut self, writes: bool) -> Result<(), Stop> {
        let number = self.token >> 11 & 0x1F;
        let dimension = names::dimension(number);
        self.text.mark(OPCODE, &format!("_{dimension}"));
        if writes {
            self.access();
        } else if matches!(number, 4 | 9) {
            self.text.push(&format!("({})", self.token >> 16 & 0x7F));
        }
        // 型は、引数の後ろの語にある。
        let mut ahead = *self.words;
        Operand::read(&mut ahead)?;
        let components = ahead.next()?;
        self.text.push(&format!(" {} ", names::components(components)));
        self.range(if writes { "U" } else { "T" })?;
        self.words.next()?;
        self.space()
    }

    /// 頭の語の旗だけの宣言の、名前の後ろの字。
    ///
    /// # 契約
    /// - 拒む: 旗だけの宣言でなければ `None`
    /// - 後: 旗の値の名前。無い値は `???` か空 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
    fn flags(&self, number: u32) -> Option<String> {
        let value = self.token >> 11;
        Some(match number {
            0x5C => format!(" {} ", topology(value & 0x3F)),
            0x5D => format!(" {} ", primitive(value & 0x3F)),
            0x6A => {
                let names = names::raised(self.token, &GLOBAL_FLAGS);
                if names.is_empty() { "none".to_owned() } else { format!(" {}", names.join(" | ")) }
            }
            0x71 => " ".to_owned(),
            0x93 | 0x94 => format!(" {}", value & 0x3F),
            0x95 => format!(" {}", ["???", "domain_isoline", "domain_tri", "domain_quad"].get(usize::try_from(value & 3).ok()?).absent(Absent::PastEnd, &"???")),
            0x96 => format!(" {}", ["???", "partitioning_integer", "partitioning_pow2", "partitioning_fractional_odd", "partitioning_fractional_even"].get(usize::try_from(value & 7).ok()?).absent(Absent::PastEnd, &"???")),
            0x97 => ["", " output_point", " output_line", " output_triangle_cw", " output_triangle_ccw"].get(usize::try_from(value & 7).ok()?).copied().absent_default(Absent::PastEnd).to_owned(),
            _ => return None,
        })
    }
}

/// 命令の始まり。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// 命令の番号。
    pub number: u32,
    /// 始めの語。
    pub token: u32,
}

/// 番号 `number`・頭の語 `token` の宣言 `opcode` を読んで文にする。
///
/// # 契約
/// - 拒む: 引数を読めなければその [`Stop`]
/// - 後: 名前と、宣言ごとの形の引数 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
/// - 失敗: 変えうる words — 途中まで読む。変えうる text — 途中まで書く
#[flux_rs::spec(fn(&mut Code, &mut Text, Look, Head, Opcode) -> Result<(), Stop>)]
pub fn write(words: &mut Code<'_>, text: &mut Text, look: Look, Head { number, token }: Head, opcode: Opcode) -> Result<(), Stop> {
    let extras = Extras::read(token, words)?;
    text.mark(OPCODE, &[opcode.name, extras.suffix()].concat());
    text.push(&extras.lists());
    let mut writer = Writer { words, text, look, token };
    if let Some(flags) = writer.flags(number) {
        writer.text.push(&flags);
        return Ok(());
    }
    writer.arguments(number)
}
