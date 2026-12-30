//! 文字の並び (ID2D1RenderTarget::DrawGlyphRun) を、書体から読み終えるまで。
//!
//! 書体は DirectWrite の物なので、面の方法で字のファイルの道筋と面の番号を尋ねる。尋ね終えるまでの残りは続き ([`Waiting`]) に
//! 持つので、どこで保存しても続きから動く。読み終えた並びを描くのは殻 ([`Glyphing::Draw`])。

use sake_save::Save;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, EnumNumber};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Invoke, Returned};
use sake_winapi::step::{Ask, Halt, Operation, Step};

use crate::cases::D2d1Case;
use crate::drawing::{given, refused, words};
use crate::paints::{Painter, ready};
use crate::places::{Table, pair_words, right_to_left};

mod loading;
#[cfg(test)]
mod tests;

/// 一度に描く字の数の上限 (グリフの番号の種類の数)。
const MOST_GLYPHS: u32 = 1 << 16;

/// ゲストの渡した字の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Run {
    /// 描画先。
    pub target: u32,
    /// ブラシ。
    pub brush: u32,
    /// 書体の面。
    pub face: u32,
    /// 基線の原点。
    pub origin: [Real; 2],
    /// 字の大きさ (DIP)。
    pub em: Real,
    /// グリフの番号。
    pub glyphs: Vec<u16>,
    /// 渡された送り幅。
    pub advances: Option<Vec<Real>>,
    /// 渡されたずらし (進む向きと上)。
    pub offsets: Option<Vec<[Real; 2]>>,
    /// 右から左か。
    pub right_to_left: bool,
    /// 測り方。
    pub measuring: u32,
    /// 描画先の描画の設定 (無ければ 0)。
    pub params: u32,
    /// 設定から読んだ、ガンマ・コントラスト・ClearType の強さ (単精度のビット)・画素の並び・方法。
    pub read: Vec<u32>,
    /// 書体の模倣 (DWRITE_FONT_SIMULATIONS: 太字は 1、斜体は 2)。
    pub simulations: u32,
}

/// 書体の方法を呼んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Waiting {
    /// 模した太字と斜体を聞いた。
    Simulated(Run),
    /// 字のファイルを聞いた。
    Filed(Run),
    /// ファイルの鍵を聞いた。
    Keyed {
        /// 並び。
        run: Run,
        /// ファイル。
        file: u32,
    },
    /// ファイルを読む物を聞いた。
    Loaded {
        /// 並び。
        run: Run,
        /// ファイル。
        file: u32,
        /// 鍵の番地と長さ。
        key: [u32; 2],
    },
    /// 手元のファイルを読む物かを尋ねた。
    Queried {
        /// 並び。
        run: Run,
        /// ファイル。
        file: u32,
        /// 鍵の番地と長さ。
        key: [u32; 2],
        /// 読む物。
        loader: u32,
    },
    /// 道筋を聞いた。
    Pathed {
        /// 並び。
        run: Run,
        /// 返す物 (ファイル、読む物、手元のファイルを読む物)。
        held: Vec<u32>,
    },
    /// 一つ返した。
    Releasing {
        /// 並び。
        run: Run,
        /// 残りの返す物。
        held: Vec<u32>,
        /// 道筋の最後の名前。
        name: Vec<u16>,
    },
    /// 面の番号を聞いた。
    Indexed {
        /// 並び。
        run: Run,
        /// 道筋の最後の名前。
        name: Vec<u16>,
    },
    /// 描画の設定の値を一つ読んだ。
    Tuned(Run),
    /// 描いた。
    Drawn,
}

/// 字の並びを描くまでの頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Glyphing {
    /// ゲストの方法を呼ぶ。
    Call(Invoke),
    /// float を返すゲストの方法を呼ぶ。
    Single(Invoke),
    /// 読み終えた並びを、道筋の最後の名前 `name` の面 `index` で描く。
    Draw {
        /// 並び。
        run: Run,
        /// ファイルの名前。
        name: Vec<u16>,
        /// 面の番号。
        index: u32,
    },
}

impl Ask for Glyphing {
    type Reply = Returned;
}

type Stepped = Result<Step<Glyphing, Waiting>, Halt>;

/// 何もせずに 0 を答える。
const fn done() -> Stepped {
    Ok(Step::Done(sake_winapi::step::Answer::new(0)))
}

/// 番地 `base` から並んだ `count` 個の 16 ビットの数。
fn shorts(guest: &mut Guest<'_>, base: u32, count: u32) -> Result<Vec<u16>, Halt> {
    (0..count).map(|at| Ok(u16::from_le_bytes(guest.read::<2>(Va::new(Table { base, stride: 2 }.at(at)))?))).collect()
}

/// 番地 `base` から並んだ `count` 語。
fn longs(guest: &mut Guest<'_>, base: u32, count: u32) -> Result<Vec<u32>, Halt> {
    (0..count).map(|at| Ok(u32::from_le_bytes(guest.read::<4>(Va::new(Table { base, stride: 4 }.at(at)))?))).collect()
}

/// 描く方法に渡された引数。
struct Given {
    this: u32,
    origin: [Real; 2],
    run: Va,
    brush: u32,
    measuring: u32,
}

/// 番地の並びの字の並びを読んで、書体を尋ね始める。
fn begin(writing: &mut Painter<'_>, Given { this, origin, run, brush, measuring }: Given) -> Stepped {
    given(&[run])?;
    let [face, em, count, indices, advances, offsets, sideways, level] = words::<8>(&mut writing.guest, run)?;
    let readied = ready(writing.painting, this, Some(brush)).map_err(refused)?;
    if !readied || count == 0 {
        return done();
    }
    if sideways != 0 || count > MOST_GLYPHS || face == 0 {
        return Err(refused(D2d1Case::UnmeasuredText));
    }
    let glyphs = shorts(&mut writing.guest, indices, count)?;
    let spaced = (advances != 0).then(|| longs(&mut writing.guest, advances, count)).transpose()?.map(|words| words.into_iter().map(Real::from_bits).collect());
    let moved = (offsets != 0)
        .then(|| longs(&mut writing.guest, offsets, pair_words(count)))
        .transpose()?
        .map(|words| words.as_chunks::<2>().0.iter().map(|offset| offset.map(Real::from_bits)).collect());
    let params = writing.painting.drawn(this).ok_or_else(|| refused(D2d1Case::NotObject))?.params;
    let read = Vec::new();
    let run = Run { target: this, brush, face, origin, em: Real::from_bits(em), glyphs, advances: spaced, offsets: moved, right_to_left: right_to_left(level), measuring, params, read, simulations: 0 };
    loading::tuned(&mut writing.guest, run)
}

/// ID2D1RenderTarget::DrawGlyphRun。
pub struct DrawGlyphRun;

impl Operation for DrawGlyphRun {
    type Args = (ComObject, Real, Real, Va, ComObject, EnumNumber);
    type State<'a> = Painter<'a>;
    type Ask = Glyphing;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 描画先でないか、NULL の並びかブラシ、横倒しの字、多すぎる字
    /// - 後: 描いている間でなければ何も描かずに覚える。字が無ければ何もしない。他は描画の設定か書体を尋ねる @test(sake_d2d1_core::glyphs::tests::a_run_is_read_and_drawn) @test(sake::guests d2dtext::the_default_host_matches_windows)
    fn start(mut writing: Painter<'_>, (this, x, y, run, brush, measuring): Self::Args) -> Stepped {
        begin(&mut writing, Given { this: this.0, origin: [x, y], run, brush: brush.0, measuring: measuring.0 })
    }

    /// # 契約
    /// - 拒む: 方法の失敗、手元のファイルでない書体
    /// - 後: 次の呼び出しか、描く頼み @test(sake_d2d1_core::glyphs::tests::a_run_is_read_and_drawn)
    fn resume(writing: Painter<'_>, next: Waiting, returned: Returned) -> Stepped {
        loading::resume(writing, next, &returned)
    }
}

/// ID2D1DeviceContext::DrawGlyphRun (字の並びの説明を受ける版)。説明は字の区切りを伝えるだけで、描き方を変えない。
pub struct DrawDescribedGlyphRun;

impl Operation for DrawDescribedGlyphRun {
    type Args = (ComObject, Real, Real, Va, Va, ComObject, EnumNumber);
    type State<'a> = Painter<'a>;
    type Ask = Glyphing;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: [`DrawGlyphRun`] の拒むもの
    /// - 後: [`DrawGlyphRun`] と同じ @test(sake::guests d2dtext::the_default_host_matches_windows)
    fn start(mut writing: Painter<'_>, (this, x, y, run, _description, brush, measuring): Self::Args) -> Stepped {
        begin(&mut writing, Given { this: this.0, origin: [x, y], run, brush: brush.0, measuring: measuring.0 })
    }

    /// # 契約
    /// - 後: [`DrawGlyphRun`] と同じ @test(sake::guests d2dtext::the_default_host_matches_windows)
    fn resume(writing: Painter<'_>, next: Waiting, returned: Returned) -> Stepped {
        loading::resume(writing, next, &returned)
    }
}

/// IDWriteTextRenderer::DrawGlyphRun。
pub struct RendererGlyphRun;

impl Operation for RendererGlyphRun {
    type Args = (ComObject, Va, Real, Real, EnumNumber, Va, Va, ComObject);
    type State<'a> = Painter<'a>;
    type Ask = Glyphing;
    type Next = Waiting;

    /// # 契約
    /// - 拒む: 描き手でないポインタ、描く効果、[`DrawGlyphRun`] の拒む並び
    /// - 後: 描き手のブラシで [`DrawGlyphRun`] と同じに描く @test(sake_d2d1_core::glyphs::tests::a_renderer_needs_no_effect) @test(sake::guests d2dlayout::the_default_host_matches_windows)
    fn start(mut writing: Painter<'_>, (this, _context, x, y, measuring, run, _description, effect): Self::Args) -> Stepped {
        let painter = writing.painting.renderer(this.0).map_err(refused)?;
        if effect.0 != 0 {
            return Err(refused(D2d1Case::UnmeasuredText));
        }
        begin(&mut writing, Given { this: painter.target, origin: [x, y], run, brush: painter.brush, measuring: measuring.0 })
    }

    /// # 契約
    /// - 後: [`DrawGlyphRun`] と同じ @test(sake::guests d2dlayout::the_default_host_matches_windows)
    fn resume(writing: Painter<'_>, next: Waiting, returned: Returned) -> Stepped {
        loading::resume(writing, next, &returned)
    }
}
