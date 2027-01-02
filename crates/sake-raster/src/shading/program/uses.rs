//! シェーダーが何を使うか。

use super::{Recipe, Step, Tap};

impl Recipe {
    /// 出力のレジスタ `register` を書くか (画素の段では、その番号の描く先を書くか)。
    ///
    /// # 契約
    /// - 後: 宣言した出力だけが真 @test(sake::guests d3d11mrt::the_default_host_matches_windows)
    #[must_use]
    pub fn writes(&self, register: usize) -> bool {
        u32::try_from(register).ok().and_then(|at| self.declared.checked_shr(at)).is_some_and(|rest| rest & 1 != 0)
    }

    /// 標本と、四つをまとめて読む命令ごとの、読む口の組と、基準と比べるか。
    ///
    /// # 契約
    /// - 後: 命令の順 @test(sake::guests d3d11compare::the_default_host_matches_windows)
    #[must_use]
    pub fn taps(&self) -> Vec<Tap> {
        self.steps
            .iter()
            .filter_map(|step| match step {
                Step::Sample(sample) => Some(Tap { view: sample.view, sampler: sample.sampler, compared: sample.reference.is_some() }),
                Step::Gather(gather) => Some(Tap { view: gather.view, sampler: gather.sampler, compared: gather.reference.is_some() }),
                Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::SinCos(..) | Step::Choose(..) | Step::Dot(..) | Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Loop | Step::Leave(..) | Step::EndLoop(_) | Step::Return | Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Size(_) | Step::Count(..) | Step::Length(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) | Step::Extract(..) => None,
            })
            .collect()
    }

    /// WGSL に書き直した画素の段で塗れるか。書き直していない命令が一つでもあれば偽。命令の種類を足すと、ここで決めるまで通らない。
    ///
    /// # 契約
    /// - 後: テクセルを整数の番地で読む命令・ビットの欄の命令・計算の段の命令・ずれのある標本が無ければ真 @test(only_translated_steps_go_to_the_gpu)
    #[must_use]
    pub fn translatable(&self) -> bool {
        self.steps.iter().all(|step| match step {
            Step::Sample(sample) => sample.moved == [0; 3] && !sample.form.is_line(),
            Step::One(..) | Step::Two(..) | Step::Mad(..) | Step::IntMad(..) | Step::Product(..) | Step::Quotient(..) | Step::SinCos(..) | Step::Choose(..) | Step::Dot(..) | Step::Discard(..) | Step::If(..) | Step::Else(_) | Step::EndIf | Step::Loop | Step::Leave(..) | Step::EndLoop(_) | Step::Return => true,
            Step::Store(..) | Step::Load(..) | Step::Poke(..) | Step::Fetch(..) | Step::Texel(_) | Step::Size(_) | Step::Gather(_) | Step::Count(..) | Step::Length(..) | Step::Meet | Step::Atomic(..) | Step::Insert(..) | Step::Extract(..) => false,
        })
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::{Recipe, Step};
    use crate::shading::program::Stage;

    proptest! {
        #[test]
        fn only_translated_steps_go_to_the_gpu(before in 0usize..4, unwritten in any::<bool>()) {
            let mut code = Recipe::nothing(Stage::Pixel);
            code.steps = std::iter::repeat_n(Step::Return, before).chain(unwritten.then_some(Step::Meet)).collect();
            prop_assert_eq!(code.translatable(), !unwritten);
        }
    }
}
