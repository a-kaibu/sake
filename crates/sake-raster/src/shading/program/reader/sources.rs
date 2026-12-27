//! 読み書きの命令の相手を読む。
use super::*;

impl Reader {
    /// 口の種類と番号の指す、並べ方が `fits` を満たすバッファ。
    ///
    /// # 契約
    /// - 拒む: 宣言の無い口か、並べ方が合わなければ `None`
    /// - 後: 口と構造のバイト数 @test(a_compute_shader_is_read)
    pub(super) fn declared<F: Fn(Layout) -> bool>(&self, operand: &Operand, fits: F) -> Option<Source> {
        let slot = u32::try_from(operand.slot()?).ok()?;
        let (space, layout) = match bits(operand.token, 12, 8) {
            7 => (Space::Read, self.code.bindings.iter().find(|binding| !binding.written && binding.slot == slot)?.layout),
            30 => (Space::Written, self.code.bindings.iter().find(|binding| binding.written && binding.slot == slot)?.layout),
            31 => (Space::Shared, self.code.shared.iter().find(|shared| shared.slot == slot)?.layout),
            _ => return None,
        };
        let stride = match layout {
            Layout::Structured(stride) => stride,
            Layout::Typed | Layout::Raw => 4,
        };
        fits(layout).then_some(Source { space, slot, stride })
    }

    /// 次の読む相手のバッファと、語の並べ替え。
    ///
    /// # 契約
    /// - 拒む: 合うバッファでなければ `None`
    /// - 後: 口と並べ替え @test(a_compute_shader_is_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn source<F: Fn(Layout) -> bool>(&self, words: &mut Tokens<'_>, fits: F) -> Option<(Source, [usize; PARTS])> {
        let operand = Operand::read(words)?;
        Some((self.declared(&operand, fits)?, operand.parts()?))
    }

    /// 次の書く相手のバッファと、書く語の数。
    ///
    /// # 契約
    /// - 拒む: 順番の無い見え方の合うバッファでないか、覆いが x から続く要素でなければ `None`
    /// - 後: 口と数 @test(a_compute_shader_is_read)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn target<F: Fn(Layout) -> bool>(&self, words: &mut Tokens<'_>, fits: F) -> Option<(Source, usize)> {
        let operand = Operand::read(words)?;
        let count = match bits(operand.token, 4, 4) {
            0x1 => 1,
            0x3 => 2,
            0x7 => 3,
            0xF => 4,
            _ => return None,
        };
        let source = self.declared(&operand, fits)?;
        (source.space != Space::Read).then_some((source, count))
    }
}
