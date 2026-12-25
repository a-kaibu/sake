//! ソースの一番外側。

use sake_shader::preprocess::Kind as Lexeme;
use crate::declare::Head;
use crate::reader::Halt;
use crate::scope::Symbol;
use crate::tree::Block;
use crate::usage::Spot;
use crate::{Compiler, words};

impl Compiler {
    /// ソースを終わりまで読む。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: ソースを終わりまで読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(super) fn unit(&mut self) -> Result<(), Halt> {
        while self.read.glance(0)?.kind != Lexeme::End {
            self.item()?;
        }
        Ok(())
    }

    /// 宣言1つ。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 宣言1つ @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    fn item(&mut self) -> Result<(), Halt> {
        if self.read.eat(b";")? {
            return Ok(());
        }
        let bracketed = self.read.at(b"[")?;
        let attributes = self.attributes()?;
        let token = self.read.glance(0)?;
        let text = self.read.text(&token).to_vec();
        let word = token.kind == Lexeme::Word;
        match text.as_slice() {
            b"cbuffer" | b"tbuffer" if word && !bracketed => return self.buffer(),
            b"typedef" if word && !bracketed => return self.alias(),
            b"namespace" if word && !bracketed => return self.namespace(),
            b"fxgroup" if word && !bracketed => return self.group(),
            _ if word && !bracketed && words::technique(&text) => return self.technique(),
            _ => {}
        }
        self.ready_type(Spot::Global)?;
        let made = matches!(text.as_slice(), b"struct" | b"class" | b"interface");
        let (usage, kind) = self.specifier(Spot::Global)?;
        let head = Head { usage, kind };
        if made && self.read.at(b";")? {
            let nameless = head.kind.as_struct().is_some_and(|own| own.name.is_empty());
            if !nameless || self.block.is_some() {
                self.read.read_on()?;
                return self.settle();
            }
        }
        let token = self.declarator()?;
        if self.read.at(b"(")? {
            return self.function(&head, token, attributes);
        }
        if bracketed {
            return Err(self.unexpected());
        }
        self.variables(&head, token)?;
        self.settle()
    }

    /// `cbuffer` か `tbuffer`。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 中の変数を、宣言の順にバッファーへ加える @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    fn buffer(&mut self) -> Result<(), Halt> {
        let texture = self.read.at(b"tbuffer")?;
        self.read.read_on()?;
        let token = self.declarator()?;
        let name = self.read.text(&token).to_vec();
        let marks = self.marks()?;
        if let (Some(place), true) = (marks.place, marks.semantic.is_some()) {
            self.warn(place, "X3202", &[b"usage semantics do not apply to cbuffers"]);
        }
        if let Some(register) = marks.registers.first() {
            let text = match (texture, register.letter) {
                (true, b't') | (false, b'b') => None,
                (true, _) => Some("'t'"),
                (false, b'c') => Some("'b'"),
                (false, _) => Some("'b' or 'c'"),
            };
            if let Some(text) = text {
                self.homeless(register.place, "X3530", format!("invalid register specification, expected {text} binding"));
            } else if register.profile.is_some() && !texture {
                self.homeless(register.whole, "X3515", "User defined constant buffer slots cannot be target specific".to_owned());
            }
        }
        self.annotations()?;
        self.expect(b"{")?;
        let own = self.program.blocks.len();
        let register = marks.registers.first().map(|own| crate::tree::Register { number: own.base, ..own.clone() });
        self.program.blocks.push(Block { name, texture, register, variables: Vec::new() });
        let outer = self.block.replace(own);
        let first = self.program.variables.len();
        self.items()?;
        self.block = outer;
        self.gathered(own, first);
        self.settle()
    }

    /// `}` までの宣言。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `}` の後ろまで、宣言を順に読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    fn items(&mut self) -> Result<(), Halt> {
        while !self.read.eat(b"}")? {
            if self.read.glance(0)?.kind == Lexeme::End {
                return Err(self.unexpected());
            }
            self.item()?;
        }
        Ok(())
    }

    /// `cbuffer` の中の変数を集め、`packoffset` の書き方を確かめる。
    ///
    /// # 契約
    /// - 後: `cbuffer` の中の変数を集め、`packoffset` の書き方を確かめる @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, usize, usize) -> ())]
    fn gathered(&mut self, own: usize, first: usize) {
        let home = crate::tree::Home::Global(Some(own));
        let numbers: Vec<usize> = (first..self.program.variables.len())
            .filter(|&number| self.program.variables.get(number).is_some_and(|variable| variable.home == home))
            .collect();
        let placed = numbers.iter().filter(|&&number| self.program.variables.get(number).is_some_and(|own| own.offset.is_some())).count();
        if placed != 0 && placed != numbers.len() {
            let loose = numbers.iter().filter_map(|&number| self.program.variables.get(number)).find(|own| own.offset.is_none());
            if let Some(place) = loose.map(|own| own.place) {
                self.wrong(place, "X3530", &[b"cannot mix packoffset elements with nonpackoffset elements in a cbuffer"]);
            }
        }
        if let Some(block) = self.program.blocks.get_mut(own) {
            block.variables = numbers;
        }
    }

    /// `namespace`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 中の宣言の名前の頭に、名前空間の名前と `::` を付けて読む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    fn namespace(&mut self) -> Result<(), Halt> {
        self.read.read_on()?;
        let token = self.declarator()?;
        let name = self.read.text(&token).to_vec();
        self.expect(b"{")?;
        let full = self.qualified(&name);
        if self.scopes.global(&full).is_none() {
            self.scopes.put_global(full.clone(), Symbol::Other);
        }
        let outer = core::mem::replace(&mut self.prefix, [full.as_slice(), b"::"].concat());
        self.items()?;
        self.prefix = outer;
        Ok(())
    }
}
