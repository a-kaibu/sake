//! テクスチャを読む命令を進める。

use super::*;
use crate::shading::sizes;

impl Machine<'_> {
    /// 標本の命令 `sample`。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn sample<S: Sampling>(&mut self, sample: &Sample, live: &Lane, from: &S) {
        let at = self.register(&sample.at);
        let reference = sample.reference.map(|reference| self.read(&reference, 0));
        let reference = reference.as_ref();
        let found = match &sample.lod {
            Lod::Slopes => from.sample(sample.view, sample.sampler, &at, Level::Slopes, reference, sample.moved),
            Lod::Given(level) => from.sample(sample.view, sample.sampler, &at, Level::Given(&self.read(level, 0)), reference, sample.moved),
            Lod::Zero => from.sample(sample.view, sample.sampler, &at, Level::Given(&NONE), reference, sample.moved),
            Lod::Biased(bias) => from.sample(sample.view, sample.sampler, &at, Level::Biased(&self.read(bias, 0)), reference, sample.moved),
            Lod::Gradients(across, down) => from.sample(sample.view, sample.sampler, &at, Level::Gradients(&self.register(across), &self.register(down)), reference, sample.moved),
        };
        let made = sample.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&sample.to, &made, live);
    }

    /// テクセルを読む命令 `load`。
    ///
    /// # 契約
    /// - 後: ずれを足した番地のテクセルを並べ替えて書いた。枚の並びでも立体でもない資源の奥行きの番地は読まない @test(sake::guests d3d11fetch::the_default_host_matches_windows)
    pub(super) fn load_texel<S: Sampling>(&mut self, load: &TexelLoad, live: &Lane, from: &S) {
        let [across, down, deep] = load.offset;
        let mut at = [0, 1, 2, 3].map(|part| self.integer(&load.at, part));
        let moves = [across, down, if load.form == Form::Volume { deep } else { 0 }];
        for (at, moved) in at.iter_mut().zip(moves) {
            for at in at.iter_mut() {
                *at = at.wrapping_add_signed(moved);
            }
        }
        if load.form == Form::Plane {
            let [_, _, deep, _] = &mut at;
            *deep = NONE;
        }
        let found = from.texel(load.view, &at);
        let made = load.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&load.to, &made, live);
    }

    /// 大きさを読む命令 `ask`。
    ///
    /// # 契約
    /// - 後: 画素ごとの段の大きさを並べ替えて書いた @test(sake::guests d3d11sizes::the_default_host_matches_windows)
    pub(super) fn size<S: Sampling>(&mut self, ask: &SizeAsk, live: &Lane, from: &S) {
        let levels = self.integer(&ask.level, 0);
        let found: [[u32; PARTS]; LANES] = levels.map(|level| sizes::answer(ask.form, ask.answer, from.extent(ask.view, level)));
        let made = ask.parts.map(|part| found.map(|words| words.get(part).copied().absent(Absent::PastEnd, 0)));
        self.write(&ask.to, &made, live);
    }

    /// 四つのテクセルをまとめて読む命令 `gather`。
    ///
    /// # 契約
    /// - 後: 並べ替えた四つの値を書いた @test(sake::guests d3d11gather::the_default_host_matches_windows)
    pub(super) fn gather<S: Sampling>(&mut self, gather: &Gather, live: &Lane, from: &S) {
        let at = self.register(&gather.at);
        let shift = match gather.shift {
            Shift::Fixed([across, down, _]) => [across, down].map(|moved| [moved; LANES]),
            Shift::Given(read) => [0, 1].map(|part| self.integer(&read, part).map(six)),
        };
        let pick = Pick { channel: gather.channel, reference: gather.reference.map(|reference| self.read(&reference, 0)), shift };
        let found = from.gather(gather.view, gather.sampler, &at, &pick);
        let made = gather.parts.map(|part| found.get(part).copied().absent(Absent::PastEnd, NONE));
        self.write(&gather.to, &made, live);
    }
}

/// レジスタのずれの語の、下の 6 ビットの 2 の補数。
///
/// # 契約
/// - 後: -32 から 31 @test(a_given_shift_keeps_six_bits)
const fn six(word: u32) -> i32 {
    word.cast_signed().wrapping_shl(26).wrapping_shr(26)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::six;

    proptest! {
        #[test]
        fn a_given_shift_keeps_six_bits(shift in -32i32..32, high in 0u32..64) {
            let word = (shift.cast_unsigned() & 63) | high.wrapping_shl(6);
            prop_assert_eq!(six(word), shift);
        }
    }
}
