//! 有効にした機能の集まり。

use super::*;

/// 機能ごとの入り切り。[`Cap`] の並びの番号のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Enables(pub(super) u64);

// 一つの機能に一つのビット。
const _: () = assert!(Cap::ALL.len() <= 64, "機能の数が 64 ビットに収まらない");

/// 1 変数と 2 変数の評価器の機能のビット。
pub(super) const EVALUATORS: [u64; 2] = [Enables::family(Cap::ALL, 0xd90), Enables::family(Cap::ALL, 0xdb0)];

impl Default for Enables {
    /// 作ったときは GL_DITHER と GL_MULTISAMPLE だけが入っている。
    fn default() -> Enables {
        let mut enables = Enables(0);
        enables.set(Cap::Dither, true);
        enables.set(Cap::Multisample, true);
        enables
    }
}

impl Enables {
    /// 機能 `cap` のビット。
    ///
    /// # 契約
    /// - 後: [`Cap::ALL`] の並びの番号のビット一つ @test(each_cap_is_its_own_switch)
    pub(super) const fn bit(cap: Cap) -> u64 {
        1u64.rotate_left(cap.index())
    }

    /// 機能の並び `rest` のうち、語が `first` から続く評価器のビット。
    ///
    /// # 契約
    /// - 後: `first` から `first + 8` の語の機能のビットだけが立つ @test(the_last_evaluator_stays)
    pub(super) const fn family(rest: &[Cap], first: u32) -> u64 {
        match rest.split_first() {
            Some((cap, rest)) => Enables::family(rest, first) | if first <= cap.word() && cap.word() <= first | 8 { Enables::bit(*cap) } else { 0 },
            None => 0,
        }
    }

    /// 機能 `cap` が入っているか。
    ///
    /// # 契約
    /// - 後: 最後に [`Enables::set`] した値 @test(each_cap_is_its_own_switch)
    #[must_use]
    pub const fn has(self, cap: Cap) -> bool {
        self.0 & Enables::bit(cap) != 0
    }

    /// 何も入っていない。
    pub const NONE: Enables = Enables(0);

    /// テクスチャの単位ごとに持つ機能のビット。
    const PER_UNIT: u64 = Enables::bit(Cap::Texture1d) | Enables::bit(Cap::Texture2d) | Enables::bit(Cap::TextureGenS) | Enables::bit(Cap::TextureGenT) | Enables::bit(Cap::TextureGenR) | Enables::bit(Cap::TextureGenQ);

    /// 単位ごとに持つ機能か。
    ///
    /// # 契約
    /// - 後: テクスチャの入り切りと座標の作り方だけ真 @test(sake-gl state::random::units_come_back)
    #[must_use]
    pub(crate) const fn is_per_unit(cap: Cap) -> bool {
        Enables::PER_UNIT & Enables::bit(cap) != 0
    }

    /// 座標を作る機能か。
    ///
    /// # 契約
    /// - 後: GL_TEXTURE_GEN_S・T・R・Q だけ真 @test(sake::guests gl2units::the_default_host_matches_windows)
    #[must_use]
    pub(crate) const fn is_generator(cap: Cap) -> bool {
        matches!(cap, Cap::TextureGenS | Cap::TextureGenT | Cap::TextureGenR | Cap::TextureGenQ)
    }

    /// 単位ごとに持つ機能だけ。
    ///
    /// # 契約
    /// - 後: 他の機能は切れる @test(sake-gl state::random::units_come_back)
    #[must_use]
    pub const fn per_unit(self) -> Enables {
        Enables(self.0 & Enables::PER_UNIT)
    }

    /// 単位ごとに持つ機能を `unit` のものにする。
    ///
    /// # 契約
    /// - 後: 他の機能は変わらない @test(sake-gl state::random::units_come_back)
    pub const fn take_unit(&mut self, unit: Enables) {
        self.0 = self.0 & !Enables::PER_UNIT | unit.0 & Enables::PER_UNIT;
    }

    /// 機能 `cap` を入れるか切る (glEnable と glDisable)。1 変数か 2 変数の評価器の、最後に入っている一つは切れない (Windows の
    /// 振る舞い。guest/glset.golden の cap と attrib)。
    ///
    /// # 契約
    /// - 後: `cap` だけが `on` になる。切ると同じ変数の数の評価器が全て切れるなら何も変わらない @test(each_cap_is_its_own_switch) @test(the_last_evaluator_stays) @test(sake::guests glset::the_default_host_matches_windows)
    pub fn switch(&mut self, cap: Cap, on: bool) {
        let mut next = *self;
        next.set(cap, on);
        let kept = EVALUATORS.into_iter().any(|family| self.0 & family != 0 && next.0 & family == 0);
        if !kept {
            *self = next;
        }
    }

    /// 機能 `cap` を `on` にする。
    ///
    /// # 契約
    /// - 後: `cap` だけが `on` になる @test(each_cap_is_its_own_switch)
    pub(crate) const fn set(&mut self, cap: Cap, on: bool) {
        let bit = Enables::bit(cap);
        self.0 = if on { self.0 | bit } else { self.0 & !bit };
    }

    /// 組 `mask` で戻る機能の集まり。
    ///
    /// # 契約
    /// - 後: 戻る機能のビットだけが立つ @test(pops_restore_only_the_mask)
    #[must_use]
    pub(crate) fn restored(mask: Mask) -> Enables {
        let mut which = Enables::NONE;
        for cap in Cap::ALL {
            if cap.restored(mask) {
                which.set(*cap, true);
            }
        }
        which
    }

    /// 機能 `which` を `saved` の値にする。
    ///
    /// # 契約
    /// - 後: 他の機能は変わらない @test(pops_restore_only_the_mask)
    pub(crate) const fn restore(&mut self, saved: Enables, which: Enables) {
        self.0 = self.0 & !which.0 | saved.0 & which.0;
    }
}
