//! 効果のファイルの宣言: `technique` と状態の並び。

use super::reader::Cut;
use crate::Refusal;
use sake_shader::preprocess::{Kind as Lexeme};
use crate::expression::Start;
use crate::reader::{Halt, span};
use crate::scope::Symbol;
use crate::{Compiler, words};

/// 状態の並びに書ける関数。
const CALLS: [&str; 18] = [
    "SetVertexShader", "SetPixelShader", "SetGeometryShader", "SetHullShader", "SetDomainShader", "SetComputeShader",
    "SetRasterizerState", "SetBlendState", "SetDepthStencilState", "SetRenderTargets", "SetVertexBuffers", "SetIndexBuffer",
    "SetPrimitiveTopology", "SetVertexInputLayout", "SetSamplers", "SetShaderResources", "SetConstantBuffers", "SetStreamOut",
];

impl Compiler {
    /// `fxgroup 名前 { technique … }`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 中の技法を読み終えた所まで進む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(super) fn group(&mut self) -> Result<(), Halt> {
        self.read.read_on()?;
        if !self.read.at(b"{")? && !self.read.at(b"<")? {
            self.declarator()?;
        }
        self.annotations()?;
        self.expect(b"{")?;
        while !self.read.eat(b"}")? {
            if !words::technique(&self.upcoming()?) {
                return Err(self.unexpected());
            }
            self.technique()?;
        }
        Ok(())
    }

    /// `technique`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 中の `pass` の状態を読み終えた所まで進む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(super) fn technique(&mut self) -> Result<(), Halt> {
        self.read.read_on()?;
        if !self.read.at(b"{")? && !self.read.at(b"<")? {
            let token = self.declarator()?;
            let name = self.read.text(&token).to_vec();
            if self.fresh(&name, token.place) {
                let full = self.qualified(&name);
                self.scopes.put(full, Symbol::Other);
            }
        }
        self.annotations()?;
        self.expect(b"{")?;
        while !self.read.eat(b"}")? {
            if !words::pass(self.read.glance(0)?.kind, &self.upcoming()?) {
                return Err(self.unexpected());
            }
            self.read.read_on()?;
            if !self.read.at(b"{")? && !self.read.at(b"<")? {
                self.declarator()?;
            }
            self.annotations()?;
            self.settings()?;
        }
        self.settle()
    }

    /// 次の字句の文字。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 次の字句の文字 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<Vec<u8>, Halt>)]
    fn upcoming(&mut self) -> Result<Vec<u8>, Halt> {
        let token = self.read.glance(0)?;
        Ok(self.read.text(&token).to_vec())
    }

    /// `{ 状態 = 値 ; … }`
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 状態の名前と値を読み、`}` の後ろまで進む @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    pub(super) fn settings(&mut self) -> Result<(), Halt> {
        self.expect(b"{")?;
        while !self.read.eat(b"}")? {
            let token = self.read.glance(0)?;
            let name = self.read.text(&token).to_vec();
            let object = words::object(&name).is_some();
            if token.kind != Lexeme::Word || (words::reserved(&name) && !object) {
                return Err(self.unexpected());
            }
            self.read.read_on()?;
            if self.read.eat(b"(")? {
                let outer = core::mem::replace(&mut self.stating, true);
                let before = self.broken;
                let arguments = self.arguments();
                self.stating = outer;
                arguments?;
                if self.broken == before && !CALLS.iter().any(|own| own.as_bytes() == name) {
                    let text: [&[u8]; 3] = [b"Unrecognized FX function call (", &name, b")"];
                    self.wrong(span(token.place, self.read.last), "X3000", &text);
                }
            } else {
                if self.read.eat(b"[")? {
                    self.expression(Start::Tight)?;
                    self.expect(b"]")?;
                }
                self.expect(b"=")?;
                let outer = core::mem::replace(&mut self.stating, true);
                let value = self.state_value();
                self.stating = outer;
                value?;
            }
            self.expect(b";")?;
            self.settle()?;
        }
        Ok(())
    }

    /// 状態の値。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: 状態の値 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Halt>)]
    fn state_value(&mut self) -> Result<(), Halt> {
        if self.read.eat(b"<")? {
            self.binary(Start::Tight, crate::expression::SUM)?;
            self.expect(b">")?;
        } else if self.read.eat(b"{")? {
            loop {
                self.assignment(Start::Tight)?;
                if !self.read.eat(b",")? {
                    break;
                }
            }
            self.expect(b"}")?;
        } else if self.type_ahead(0)? && !self.maker_ahead(0)? {
            self.read.read_on()?;
        } else {
            self.expression(Start::Tight)?;
        }
        Ok(())
    }

    /// `compile` か `asm` で始まる物の値を読む。それで始まらなければ偽。
    ///
    /// # 契約
    /// - 拒む: 文法の誤りで読み続けられなければ `Err`
    /// - 後: `compile` か `asm` で始まる物の値を読む。それで始まらなければ偽 @test(sake::guests d3dcompile::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 断る所までに読んだ字句・書いた誤り・積んだ命令が残る
    ///
    /// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<bool, Halt>)]
    pub(super) fn object_literal(&mut self, word: &[u8]) -> Result<bool, Halt> {
        if word.eq_ignore_ascii_case(b"asm") || word.eq_ignore_ascii_case(b"decl") || word == b"asm_fragment" {
            self.read.read_on()?;
            if self.read.at(b"{")? {
                return Err(Halt::Cut(Cut::Refused(Refusal::ShaderAssembly)));
            }
            return Err(self.unexpected());
        }
        if word == b"sampler_state" {
            self.read.read_on()?;
            self.settings()?;
            return Ok(true);
        }
        if word != b"compile" && word != b"compile_fragment" && word != b"CompileShader" {
            return Ok(false);
        }
        let start = self.read.read_on()?.place;
        let wrapped = word == b"CompileShader";
        if wrapped {
            self.expect(b"(")?;
        }
        self.declarator()?;
        if wrapped {
            self.expect(b",")?;
        }
        let token = self.declarator()?;
        let name = self.read.text(&token).to_vec();
        self.expect(b"(")?;
        self.arguments()?;
        if wrapped {
            self.expect(b")")?;
        }
        let place = span(start, self.read.last);
        if self.within.is_some() {
            self.wrong(place, "X3064", &[b"object literals are not allowed inside functions"]);
        } else if !matches!(self.lookup(&name), Some(Symbol::Function(_))) {
            self.wrong(place, "X3004", &[b"undeclared identifier '", &name, b"'"]);
        }
        Ok(true)
    }
}
