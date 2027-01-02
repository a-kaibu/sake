//! テクスチャを読む命令を進める。

use super::*;
use crate::shading::sizes;

impl Machine<'_> {
    /// 標本の命令 `sample`。
    ///
    /// # 契約
    /// - 後: 並べ替えた標本を書いた @test(sake::guests d3d11draw::the_default_host_matches_windows)
    pub(super) fn sample<S: Sampling>(&mut self, sample: &Sample, live: &Lane, from: &S) {
        let at = line_place(sample.form, &self.register(&sample.at));
        let reference = sample.reference.map(|reference| self.read(&reference, 0));
        let reference = reference.as_ref();
        let found = match &sample.lod {
            Lod::Slopes => from.sample(sample.view, sample.sampler, &at, Level::Slopes, reference, sample.moved),
            Lod::Given(level) => from.sample(sample.view, sample.sampler, &at, Level::Given(&self.read(level, 0)), reference, sample.moved),
            Lod::Zero => from.sample(sample.view, sample.sampler, &at, Level::Given(&NONE), reference, sample.moved),
            Lod::Biased(bias) => from.sample(sample.view, sample.sampler, &at, Level::Biased(&self.read(bias, 0)), reference, sample.moved),
            Lod::Gradients(across, down) => {
                let (across, down) = (line_change(sample.form, self.register(across)), line_change(sample.form, self.register(down)));
                from.sample(sample.view, sample.sampler, &at, Level::Gradients(&across, &down), reference, sample.moved)
            }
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
        let mut at = line_address(load.form, [0, 1, 2, 3].map(|part| self.integer(&load.at, part)));
        let moves = [across, if load.form.is_line() { 0 } else { down }, if load.form == Form::Volume { deep } else { 0 }];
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
        // 画素ごとに走るので、配列の `map` を使わず書き下す。
        let mut made = [NONE; PARTS];
        for (lane, level) in levels.into_iter().enumerate() {
            let words = sizes::answer(ask.form, ask.answer, from.extent(ask.view, level));
            for (to, part) in made.iter_mut().zip(ask.parts) {
                if let Some(to) = to.get_mut(lane) {
                    *to = words.get(part).copied().absent(Absent::PastEnd, 0);
                }
            }
        }
        self.write(&ask.to, &made, live);
    }

    /// 読み `read` の `part` の要素の、画素ごとのテクセルのずれ。
    fn shifts(&self, read: &Read, part: usize) -> [i32; LANES] {
        let mut made = [0; LANES];
        for (to, word) in made.iter_mut().zip(self.integer(read, part)) {
            *to = six(word);
        }
        made
    }

    /// 四つのテクセルをまとめて読む命令 `gather`。
    ///
    /// # 契約
    /// - 後: 並べ替えた四つの値を書いた @test(sake::guests d3d11gather::the_default_host_matches_windows)
    pub(super) fn gather<S: Sampling>(&mut self, gather: &Gather, live: &Lane, from: &S) {
        let at = self.register(&gather.at);
        let shift = match gather.shift {
            Shift::Fixed([across, down, _]) => [[across; LANES], [down; LANES]],
            Shift::Given(read) => [self.shifts(&read, 0), self.shifts(&read, 1)],
        };
        let pick = Pick { channel: gather.channel, reference: gather.reference.map(|reference| self.read(&reference, 0)), shift };
        let found = from.gather(gather.view, gather.sampler, &at, &pick);
        let [first, second, third, fourth] = gather.parts;
        let part = |part: usize| found.get(part).copied().absent(Absent::PastEnd, NONE);
        let made = [part(first), part(second), part(third), part(fourth)];
        self.write(&gather.to, &made, live);
    }
}

/// 1D の標本の座標 (列と、並びなら枚の番号) を、高さ 1 の面の座標 (列、真ん中の行、枚の番号) にする。他の次元はそのまま。
///
/// # 契約
/// - 後: 1D の行は 0.5、枚の番号は並びの y で一枚なら 0 @test(a_line_keeps_only_its_column_and_slice)
const fn line_place(form: Form, at: &Register) -> Register {
    let [u, v, w, q] = *at;
    match form {
        Form::Line => [u, [0.5f32.to_bits(); LANES], NONE, q],
        Form::Lines => [u, [0.5f32.to_bits(); LANES], v, q],
        Form::Plane | Form::Planes | Form::Volume | Form::Cube => [u, v, w, q],
    }
}

/// 1D の標本の傾きは列の成分だけを持つ。他の次元はそのまま。
///
/// # 契約
/// - 後: 1D は x のほかが 0 @test(a_line_keeps_only_its_column_and_slice)
const fn line_change(form: Form, change: Register) -> Register {
    let [u, ..] = change;
    if form.is_line() { [u, NONE, NONE, NONE] } else { change }
}

/// 1D の読む番地 (列と、並びなら枚の番号、段) を、高さ 1 の面の番地 (列、行 0、枚、段) にする。他の次元はそのまま。
///
/// # 契約
/// - 後: 1D の行は 0、枚は並びの y で一枚なら 0 @test(a_line_keeps_only_its_column_and_slice)
const fn line_address(form: Form, [across, down, deep, level]: Register) -> Register {
    match form {
        Form::Line => [across, NONE, NONE, level],
        Form::Lines => [across, NONE, down, level],
        Form::Plane | Form::Planes | Form::Volume | Form::Cube => [across, down, deep, level],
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

    use super::{Form, LANES, NONE, line_address, line_change, line_place, six};

    proptest! {
        #[test]
        fn a_line_keeps_only_its_column_and_slice(words in any::<[u32; 4]>()) {
            let at = words.map(|word| [word; LANES]);
            let [u, v, _, q] = at;
            let half = [0.5f32.to_bits(); LANES];
            prop_assert_eq!(line_place(Form::Lines, &at), [u, half, v, q]);
            prop_assert_eq!(line_address(Form::Lines, at), [u, NONE, v, q]);
            prop_assert_eq!(line_change(Form::Line, at), [u, NONE, NONE, NONE]);
            prop_assert_eq!(line_place(Form::Planes, &at), at);
            prop_assert_eq!(Form::Line.is_line(), !Form::Plane.is_line());
        }

        #[test]
        fn a_given_shift_keeps_six_bits(shift in -32i32..32, high in 0u32..64) {
            let word = (shift.cast_unsigned() & 63) | high.wrapping_shl(6);
            prop_assert_eq!(six(word), shift);
        }
    }
}
