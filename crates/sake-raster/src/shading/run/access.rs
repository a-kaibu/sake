//! バッファを読み書きする命令と数え。
use super::*;

impl Machine<'_> {
    /// 並びごとの、構造の番号 `index` と中の位置 `offset` の指すバイトの位置。
    ///
    /// # 契約
    /// - 後: 番号と構造のバイト数の積に位置を足した値 (32 ビットに収まらなければ範囲の外) @test(a_compute_shader_is_read)
    pub(super) fn addresses(&self, source: &Source, index: &Read, offset: &Read) -> Lane {
        pair(&self.integer(index, 0), &self.integer(offset, 0), |index, offset| index.saturating_mul(source.stride).saturating_add(offset))
    }

    /// 並びごとの、番地から続く 4 語。
    ///
    /// # 契約
    /// - 後: 範囲の外と結び付いていない口は 0 @test(a_compute_shader_is_read)
    pub(super) fn load(&self, source: &Source, index: &Read, offset: &Read) -> Register {
        let base = self.addresses(source, index, offset);
        core::array::from_fn(|word| {
            let past = sake_num::len32(word).absent(Absent::PastEnd, u32::MAX).saturating_mul(4);
            base.map(|at| self.bank.load(source, at.saturating_add(past)))
        })
    }

    /// 並びごとの、型のあるバッファの要素 (x は値、w は 1)。
    ///
    /// # 契約
    /// - 後: 範囲の外と結び付いていない口は全ての要素が 0 @test(a_compute_shader_is_read)
    pub(super) fn fetch(&self, source: &Source, element: &Read) -> Register {
        let at = self.integer(element, 0).map(|element| element.saturating_mul(4));
        let value = at.map(|at| self.bank.load(source, at));
        let one = at.map(|at| u32::from(self.bank.holds(source, at)));
        [value, NONE, NONE, one]
    }

    /// 生きた並びごとに、番地へ値の初めの `count` 語を書く。
    ///
    /// # 契約
    /// - 後: 範囲の中の語だけを書く @test(a_compute_shader_is_read)
    pub(super) fn poke(&mut self, source: &Source, count: usize, (index, offset): (&Read, &Read), value: &Read, live: &Lane) {
        let base = self.addresses(source, index, offset);
        let words: [Lane; PARTS] = core::array::from_fn(|part| self.integer(value, part));
        for (lane, (live, base)) in live.iter().zip(base).enumerate() {
            if *live == 0 {
                continue;
            }
            for (word, values) in words.iter().take(count).enumerate() {
                let past = sake_num::len32(word).absent(Absent::PastEnd, u32::MAX).saturating_mul(4);
                if let Some(value) = values.get(lane) {
                    self.bank.store(source.space, source.slot, base.saturating_add(past), *value);
                }
            }
        }
    }

    /// 読んだ 4 語 `words` を `parts` の順に並べ替えて書く。
    ///
    /// # 契約
    /// - 後: 覆いの要素だけを書く @test(a_compute_shader_is_read)
    pub(super) fn pick(&mut self, to: &Write, words: &Register, parts: &[usize; PARTS], live: &Lane) {
        self.parts(to, live, |_, part| parts.get(part).and_then(|at| words.get(*at)).copied().absent(Absent::PastEnd, NONE));
    }

    /// 生きた並びの順に、口の数えを足すか引いて書く。
    ///
    /// # 契約
    /// - 後: 足すときは前の値、引くときは後の値 @test(a_compute_shader_is_read)
    pub(super) fn count(&mut self, to: &Write, slot: u32, taking: bool, live: &Lane) {
        let mut values = [0; LANES];
        for (value, live) in values.iter_mut().zip(live) {
            if *live != 0 {
                *value = self.bank.count(slot, taking);
            }
        }
        self.parts(to, live, |_, _| values);
    }
}
