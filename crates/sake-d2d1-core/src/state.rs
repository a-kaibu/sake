//! 描画先の状態と、装置の文脈の描き方の番号。
//!
//! 状態を変える方法は、描いている間でなくてもよく、誤りを返さない。知らない番号は黙って捨てる (guest/d2dtarget.golden の
//! antialias・dots・matrix の行と、guest/d2dbegin.golden の saved・restored の行)。

use sake_save::Save;
use sake_vector::blend::Blend;
use sake_vector::form;

#[cfg(test)]
mod tests;

/// 最後の滑らかさ (D2D1_ANTIALIAS_MODE_ALIASED)。
pub const LAST_SMOOTHING: u32 = 1;
/// 最後の文字の滑らかさ (D2D1_TEXT_ANTIALIAS_MODE_ALIASED)。
const LAST_TEXT: u32 = 3;

/// 描画の状態の控え: D2D1_DRAWING_STATE_DESCRIPTION の 12 語と、記述 1 の混ぜ方と長さの単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Block {
    /// 記述の語。
    pub words: [u32; 12],
    /// 混ぜ方と長さの単位の番号。
    pub modes: [u32; 2],
}

impl Block {
    /// 記述 `words` の控え。混ぜ方と単位は作った直後の値。
    #[must_use]
    pub const fn of(words: [u32; 12]) -> Block {
        Block { words, modes: Modes::PLAIN.numbers() }
    }

    /// 記述 1 の 14 語。
    ///
    /// # 契約
    /// - 後: 記述の語の後に混ぜ方と単位 @test(sake_d2d1_core::state::tests::a_block_keeps_its_description)
    #[must_use]
    pub const fn described(self) -> [u32; 14] {
        let [a, b, c, d, e, f, g, h, i, j, k, l] = self.words;
        let [blend, unit] = self.modes;
        [a, b, c, d, e, f, g, h, i, j, k, l, blend, unit]
    }

    /// 記述 1 の 14 語の控え。
    ///
    /// # 契約
    /// - 後: [`Block::described`] の逆 @test(sake_d2d1_core::state::tests::a_block_keeps_its_description)
    #[must_use]
    pub const fn read(words: [u32; 14]) -> Block {
        let [a, b, c, d, e, f, g, h, i, j, k, l, blend, unit] = words;
        Block { words: [a, b, c, d, e, f, g, h, i, j, k, l], modes: [blend, unit] }
    }
}

/// 描画の状態 (D2D1_DRAWING_STATE_DESCRIPTION)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct State {
    /// 滑らかさ (D2D1_ANTIALIAS_MODE)。
    pub smoothing: u32,
    /// 文字の滑らかさ (D2D1_TEXT_ANTIALIAS_MODE)。
    pub text: u32,
    /// 印 (二つの D2D1_TAG)。
    pub tags: [u32; 4],
    /// 変換。
    pub matrix: [u32; 6],
}

impl State {
    /// 記述の 12 語 `words` の状態。
    ///
    /// # 契約
    /// - 後: [`State::words`] の逆 @kani(d2d_states_round_trip) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    #[must_use]
    pub const fn new(words: [u32; 12]) -> State {
        let [smoothing, text, a, b, c, d, xx, xy, yx, yy, x, y] = words;
        State { smoothing, text, tags: [a, b, c, d], matrix: [xx, xy, yx, yy, x, y] }
    }

    /// 記述の 12 語。
    ///
    /// # 契約
    /// - 後: 滑らかさ、文字の滑らかさ、印、変換の順 @kani(d2d_states_round_trip) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    #[must_use]
    pub const fn words(&self) -> [u32; 12] {
        let ([a, b, c, d], [xx, xy, yx, yy, x, y]) = (self.tags, self.matrix);
        [self.smoothing, self.text, a, b, c, d, xx, xy, yx, yy, x, y]
    }

    /// `asked` を写した後の状態。知らない滑らかさは、滑らかさを変える方法と同じく元のまま残る。
    ///
    /// # 契約
    /// - 後: 滑らかさと文字の滑らかさは、知る値なら `asked` のもの、知らない値なら元のもの。印と変換は `asked` のもの @kani(d2d_states_keep_known_modes) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    #[must_use]
    pub const fn restored(&self, asked: State) -> State {
        State {
            smoothing: if asked.smoothing > LAST_SMOOTHING { self.smoothing } else { asked.smoothing },
            text: if asked.text > LAST_TEXT { self.text } else { asked.text },
            ..asked
        }
    }

    /// 滑らかさを `mode` に変えた後の状態。知らない番号は黙って捨てる。
    ///
    /// # 契約
    /// - 後: 0 か 1 なら `mode`、他は元のまま。他の値は変わらない @test(sake-d2d1-core state::tests)
    #[must_use]
    pub const fn smoothed(self, mode: u32) -> State {
        if mode > LAST_SMOOTHING { self } else { State { smoothing: mode, ..self } }
    }

    /// 文字の滑らかさを `mode` に変えた後の状態。知らない番号は黙って捨てる。
    ///
    /// # 契約
    /// - 後: 0 から 3 なら `mode`、他は元のまま。他の値は変わらない @test(sake-d2d1-core state::tests)
    #[must_use]
    pub const fn lettered(self, mode: u32) -> State {
        if mode > LAST_TEXT { self } else { State { text: mode, ..self } }
    }
}

/// 最後の混ぜ方 (D2D1_PRIMITIVE_BLEND_MAX)。
const LAST_BLEND: u32 = 4;
/// 最後の長さの単位 (D2D1_UNIT_MODE_PIXELS)。
const LAST_UNIT: u32 = 1;
/// 描く方法の混ぜ方と、長さの単位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Modes {
    /// 混ぜ方 (D2D1_PRIMITIVE_BLEND)。
    blend: u32,
    /// 長さの単位 (D2D1_UNIT_MODE)。
    unit: u32,
}

impl Modes {
    /// 作った直後の、上に重ねる混ぜ方と、1/96 インチの単位。
    pub const PLAIN: Modes = Modes { blend: 0, unit: 0 };

    /// 混ぜ方を `blend` に変えた後の状態。
    ///
    /// # 契約
    /// - 後: 0 から 4 なら `blend`、他は元のまま。長さの単位は変わらない @kani(d2d_context_modes) @test(sake::guests d2dcontext::the_default_host_matches_windows)
    #[must_use]
    pub const fn blending(self, blend: u32) -> Modes {
        if blend > LAST_BLEND { self } else { Modes { blend, ..self } }
    }

    /// 長さの単位を `unit` に変えた後の状態。
    ///
    /// # 契約
    /// - 後: 0 か 1 なら `unit`、他は元のまま。混ぜ方は変わらない @kani(d2d_context_modes) @test(sake::guests d2dcontext::the_default_host_matches_windows)
    #[must_use]
    pub const fn measuring(self, unit: u32) -> Modes {
        if unit > LAST_UNIT { self } else { Modes { unit, ..self } }
    }

    /// 上に重ねる代わりの混ぜ方。上に重ねるなら `None`。
    ///
    /// # 契約
    /// - 後: 番号 1 から 4 は COPY・MIN・ADD・MAX @test(sake_d2d1_core::canvases::tests::blends_change_only_fills)
    #[must_use]
    pub const fn blend(self) -> Option<Blend> {
        match self.blend {
            0 => None,
            1 => Some(Blend::Copy),
            2 => Some(Blend::Min),
            3 => Some(Blend::Add),
            _ => Some(Blend::Max),
        }
    }

    /// 長さの単位が画素か。
    #[must_use]
    pub const fn pixels(self) -> bool {
        self.unit == LAST_UNIT
    }

    /// 混ぜ方と長さの単位の番号。
    #[must_use]
    pub const fn numbers(self) -> [u32; 2] {
        [self.blend, self.unit]
    }
}

/// 描画先の種類と形式と使い方。頼む側の 0 は、頼まない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    /// 種類 (D2D1_RENDER_TARGET_TYPE)。
    pub kind: u32,
    /// 形式と透けの扱い。
    pub format: form::Format,
    /// 使い方 (D2D1_RENDER_TARGET_USAGE) の旗。
    pub usage: u32,
}

impl Shape {
    /// 頼み `asked` が、この描画先に合うか。
    ///
    /// # 契約
    /// - 後: 種類が 0 か同じで、形式と透けが 0 か同じで、頼む使い方の旗を全て持つなら `true` (guest/d2dfail.golden)。種類を頼まずに作った描画先は D2D1_RENDER_TARGET_TYPE_HARDWARE @kani(d2d_supported_targets) @test(sake::guests d2dtarget::the_default_host_matches_windows)
    #[must_use]
    pub const fn supports(self, asked: Shape) -> bool {
        let held = if self.kind == 0 { HARDWARE } else { self.kind };
        let form::Format { code, alpha } = asked.format;
        (asked.kind == 0 || asked.kind == held) && (code == 0 || code == self.format.code) && (alpha == 0 || alpha == self.format.alpha) && asked.usage & !self.usage == 0
    }
}

/// D2D1_RENDER_TARGET_TYPE_HARDWARE。
const HARDWARE: u32 = 2;
