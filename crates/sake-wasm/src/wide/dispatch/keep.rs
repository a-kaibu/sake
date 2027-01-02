//! 64 ビットの翻訳の保存 ([`crate::shelf`] の保存の形) と、ブロックの形。

use sake_isa::Addr64;
use sake_save::Save;
use sake_ssa::Rounding;

use super::{Arch, Content, Engine, WideTranslator};
use crate::abi::Span;
use crate::shelf::{Build, Keep, Refused};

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

/// 保存する形。
#[derive(Save)]
pub(super) struct Form64 {
    entry: u64,
    start: u64,
    bytes: u32,
    exact: bool,
    wasm: Vec<u8>,
}

impl Keep<Addr64> for Content {
    type Form = Form64;

    /// 不正確の印が立っていると仮定した形は、立っていない実行で抜けるだけなので保存しない。
    ///
    /// # 契約
    /// - 後: [`Form::Rounded`] の形は無い @test(forms_that_assume_the_inexact_flag_are_not_saved)
    fn form(&self) -> Option<Form64> {
        let exact = match self.form {
            Form::Any => false,
            Form::Exact => true,
            Form::Rounded => return None,
        };
        Some(Form64 { entry: self.entry.get(), start: self.span.start.get(), bytes: self.span.bytes, exact, wasm: self.wasm.clone() })
    }

    fn restore(saved: Form64) -> Content {
        let Form64 { entry, start, bytes, exact, wasm } = saved;
        let form = if exact { Form::Exact } else { Form::Any };
        Content { entry: Addr64::new(entry), span: Span { start: Addr64::new(start), bytes }, wasm, form }
    }
}

impl<I: Arch, E: Engine<I>> WideTranslator<I, E, E::Module> {
    /// 生成するコードを決めるもの。
    fn shape(&mut self) -> String {
        let shape = (core::any::type_name::<I>(), self.profile, self.memory_path, self.shelf.engine.multiply_add());
        format!("{shape:?}")
    }

    /// 持っている翻訳のバイト列。
    ///
    /// # 契約
    /// - 後: 置き場を空にして置き場の外へ移し、[`WideTranslator::recall`] が読めるバイト列 @test(saved_blocks_are_not_translated_again)
    pub fn keep(&mut self, build: Build) -> Vec<u8> {
        let shape = self.shape();
        self.shelf.save(build, &shape)
    }

    /// [`WideTranslator::keep`] のバイト列のブロックを持つ。
    ///
    /// # 契約
    /// - 拒む: 形が違えば `Malformed`、別の翻訳器のものなら `OtherTranslator`。どちらも何も変えない
    /// - 後: 保存したブロックを持ち、境界と頁の内容が同じ入口では翻訳せずに使う @test(saved_blocks_are_not_translated_again) @test(saved_blocks_of_another_translator_are_refused)
    pub fn recall(&mut self, build: Build, bytes: &[u8]) -> Result<(), Refused> {
        let shape = self.shape();
        // 印が立っていないと仮定した形は、印が立っていると分かった翻訳器では抜けるだけになる。
        let settled = self.rounding != Rounding::Exact;
        self.shelf.restore(build, &shape, bytes, |content| !(settled && content.form == Form::Exact))
    }
}
