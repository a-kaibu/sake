//! テクスチャを読む命令を読む。

use super::*;
use super::super::super::element::Class;
use super::super::{Answer, Form, Layout, Gather, Sample, Shift, SizeAsk, TexelLoad};

impl Reader {
    /// 色を読む命令 (ld と標本と比べる標本) の指す資源の口と次元。
    ///
    /// # 契約
    /// - 後: 口の番号と宣言の次元 @test(gathered_views_are_not_lines)
    fn pictured(&self, resource: &Operand) -> Option<(usize, Form)> {
        let view = resource.slot()?;
        Some((view, self.code.form(u32::try_from(view).ok()?)))
    }

    /// 標本する命令の指す資源の口と次元。
    ///
    /// # 契約
    /// - 拒む: 整数の口は番地で読むだけなので `None`
    /// - 後: 口の番号と宣言の次元 @test(gathered_views_are_not_lines)
    fn sampled(&self, resource: &Operand) -> Option<(usize, Form)> {
        self.pictured(resource).filter(|(view, _)| u32::try_from(*view).is_ok_and(|slot| self.code.class(slot) == Class::Float))
    }

    /// まとめ読みの指す資源の口と次元。
    ///
    /// # 契約
    /// - 拒む: 1D の口はまとめ読みを持たないので `None`
    /// - 後: 口の番号と宣言の次元 @test(gathered_views_are_not_lines)
    fn planar(&self, resource: &Operand) -> Option<(usize, Form)> {
        self.sampled(resource).filter(|(_, form)| !form.is_line())
    }

    /// 頭の語 `token` のテクスチャを読む命令。
    ///
    /// # 契約
    /// - 拒む: 受けない口か引数なら `None`
    /// - 後: 命令 @test(sake::guests d3d11gather::the_default_host_matches_windows)
    /// - 失敗: 変えうる words — 途中まで読む
    pub(super) fn textured(&self, token: u32, saturate: bool, words: &mut Tokens<'_>) -> Option<Step> {
        let opcode = token & 0x7FF;
        let to = write(words, saturate)?;
        Some(match opcode {
            45 => {
                let at = integer(words)?;
                let resource = Operand::read(words)?;
                // 型のあるバッファは面を持たず、番号の要素を読む。
                if let Some(source) = self.declared(&resource, |layout| matches!(layout, Layout::Typed(_))) {
                    return Some(Step::Fetch(to, source, at, resource.parts()?));
                }
                let (view, form) = self.pictured(&resource)?;
                if form == Form::Cube {
                    return None;
                }
                Step::Texel(TexelLoad { to, at, view, parts: resource.parts()?, offset: self.offsets, form })
            }
            61 => {
                let level = integer(words)?;
                let resource = Operand::read(words)?;
                let view = resource.slot()?;
                let slot = u32::try_from(view).ok()?;
                // 宣言した口だけが次元を持つ。
                if !self.code.views.contains(&slot) {
                    return None;
                }
                let answer = match bits(token, 11, 2) {
                    0 => Answer::Float,
                    1 => Answer::Reciprocal,
                    2 => Answer::Integer,
                    _ => return None,
                };
                Step::Size(SizeAsk { to, level, view, parts: resource.parts()?, form: self.code.form(slot), answer })
            }
            69..=74 => {
                let at = read(words)?;
                let resource = Operand::read(words)?;
                let sampler = Operand::read(words)?.slot()?;
                let (view, form) = self.sampled(&resource)?;
                let (lod, reference) = match opcode {
                    69 => (Lod::Slopes, None),
                    70 => (Lod::Slopes, Some(read(words)?)),
                    71 => (Lod::Zero, Some(read(words)?)),
                    73 => (Lod::Gradients(read(words)?, read(words)?), None),
                    74 => (Lod::Biased(read(words)?), None),
                    _ => (Lod::Given(read(words)?), None),
                };
                Step::Sample(Sample { form, to, at, view, parts: resource.parts()?, sampler, lod, reference, moved: self.offsets })
            }
            _ => {
                let at = read(words)?;
                let shift = if matches!(opcode, 127 | 128) { Shift::Given(integer(words)?) } else { Shift::Fixed(self.offsets) };
                let resource = Operand::read(words)?;
                let sampler = Operand::read(words)?;
                let (view, form) = self.planar(&resource)?;
                if form == Form::Volume {
                    return None;
                }
                // 要素を選ばない口 (模型 4.1 の gather4) は赤を読む。
                let channel = match sampler.token & 3 {
                    0 => 0,
                    _ => sampler.parts()?[0],
                };
                let reference = if matches!(opcode, 126 | 128) { Some(read(words)?) } else { None };
                Step::Gather(Gather { to, at, view, parts: resource.parts()?, sampler: sampler.slot()?, channel, reference, shift })
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Class, Form, Operand, Reader, Recipe, Stage, Tokens};

    proptest! {
        #[test]
        fn gathered_views_are_not_lines(slot in 0u32..128, form in prop_oneof![Just(Form::Line), Just(Form::Lines), Just(Form::Plane), Just(Form::Planes), Just(Form::Volume), Just(Form::Cube)]) {
            let mut code = Recipe::nothing(Stage::Pixel);
            code.forms = vec![(slot, (form, Class::Float))];
            let reader = Reader { code, open: Vec::new(), offsets: [0; 3] };
            // 読む資源の口 `t` の引数 (四つの要素の並べ替えで、番号は一つ)。
            let words = [0x0010_7E46, slot];
            let operand = Operand::read(&mut Tokens(&words));
            let found = operand.and_then(|operand| reader.planar(&operand));
            prop_assert_eq!(found.is_some(), !matches!(form, Form::Line | Form::Lines));
        }
    }
}
