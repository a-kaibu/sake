//! ID3DXFont の DrawTextA と DrawTextW。
//!
//! 文字を読み、字を読み込み、行に分けて、渡されたスプライトの Draw を呼ぶ。スプライトが無ければ自分のスプライトを作って
//! Begin(D3DXSPRITE_ALPHABLEND) と End で挟む (guest/d3dxdraw.golden)。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_save::Save;
use sake_winapi::args::{ComObject, Color, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::load::{Finish, Item, Job, advance};
use super::{Answered, FontCase, Function, Next, Request, Screen, Stepped, done};
use crate::font::joined::Run;
use crate::font::text::layout::{self, CALCRECT, Frame, KNOWN, Letter, Shaped};
use crate::font::text::quads::{self, Quad};
use crate::font::text::{runs, shape};
use crate::font::text::runs::Kind;
use crate::sprite::Sprite;
use crate::sprite::operation::{self as sprite_operation, Given, Method};
use crate::sprite::calls::lifetime;

mod own;

pub use own::{Notice, Then};
pub(super) use own::{notice, released, sprited};

/// IUnknown の Release の欄。
const RELEASE: u32 = 2;
/// ID3DXSprite の Draw の欄。
const DRAW: u32 = 9;
/// 一度に読む文字の上限。
const TEXT_LIMIT: usize = 0x1_0000;
/// SHIFTJIS_CHARSET。
const SHIFTJIS: u8 = 128;
/// ANSI_CHARSET と DEFAULT_CHARSET。
const ANSI: u8 = 0;
const DEFAULT: u8 = 1;

/// 文字ごとの字の番号と送り幅と、行の寸法。
#[derive(Debug, Default)]
pub struct Measures {
    /// 渡した文字ごとの字の番号と、詰め幅を足した進み。
    pub letters: Vec<Letter>,
    /// 文字ごとの、詰め幅の無い送り幅。
    pub own: Vec<i32>,
    /// 文字ごとの、黒い箱が送り幅をはみ出すか。
    pub overhangs: Vec<bool>,
    /// tmHeight。
    pub height: i32,
    /// tmAveCharWidth。
    pub average: i32,
}

/// 並びの字の進み `letters` に、詰め幅 `adds` を足す。
///
/// # 契約
/// - 後: 字ごとの進みは元の進みと詰め幅の和 @test(kerning_adds_to_each_advance)
pub fn kern(letters: &mut [Letter], adds: &[i32]) {
    for (letter, add) in letters.iter_mut().zip(adds) {
        letter.advance = letter.advance.saturating_add(*add);
    }
}

/// 描く仕事。
#[derive(Clone, Debug, Default, Save)]
pub struct Drawing {
    /// フォント。
    pub this: u32,
    /// 渡されたスプライト (0 は無い)。
    pub sprite: u32,
    /// 書き戻す矩形 (0 は無い)。
    pub rect_at: u32,
    /// D3DCOLOR。
    pub color: u32,
    /// 並べる先。高さとタブの幅は寸法を読んでから入る。
    pub frame: Frame,
    /// 読んだ文字。
    pub units: Vec<u16>,
    /// 字の番号の並び。
    pub shaped: Shaped,
    /// `shaped` の並びごとの、一度に描くか。
    pub joined: Vec<bool>,
}

/// Draw を一つずつ出す仕事。
#[derive(Clone, Debug, Default, Save)]
pub struct Emission {
    /// スプライト。
    pub sprite: u32,
    /// 残りの Draw (後ろから)。
    pub quads: Vec<Quad>,
    /// D3DCOLOR。
    pub color: u32,
    /// DrawText の戻り値。
    pub answer: u32,
}

/// A の版の文字列を変換するコードページ。フォントの文字の集合で決まり、DEFAULT_CHARSET は ANSI コードページ。
const fn page_of(charset: u8, page: CodePage) -> Option<CodePage> {
    match charset {
        DEFAULT => Some(page),
        ANSI => Some(CodePage::Western),
        SHIFTJIS => Some(CodePage::Japanese),
        _ => None,
    }
}

/// 長さ `count` (負なら 0 まで) の文字列を読む。
fn units_at(screen: &mut Screen<'_>, at: Va, count: Number, ansi: Option<u8>) -> Result<Vec<u16>, Halt> {
    let unreadable = || Halt::Refused(FontCase::UnreadableText.into());
    let length = usize::try_from(count.0.cast_signed()).ok().map(|length| length.min(TEXT_LIMIT));
    let Some(charset) = ansi else {
        let Some(length) = length else { return screen.guest.wide_string(at, TEXT_LIMIT)?.ok_or_else(unreadable) };
        let mut bytes = vec![0; length.saturating_mul(2)];
        screen.guest.read_into(at, &mut bytes)?;
        return Ok(bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect());
    };
    let bytes = match length {
        Some(length) => {
            let mut bytes = vec![0; length];
            screen.guest.read_into(at, &mut bytes)?;
            bytes
        }
        None => screen.guest.c_string(at, TEXT_LIMIT)?.ok_or_else(unreadable)?,
    };
    let page = page_of(charset, screen.page).ok_or(Halt::Refused(FontCase::UnmeasuredCharset.into()))?;
    codepage::wide(&bytes, page).ok_or_else(unreadable)
}

/// DrawText の引数。
type DrawArgs = (ComObject, ComObject, Va, Number, Va, Flags, Color);

/// 引数を読んで、寸法を聞く。
fn start(screen: &mut Screen<'_>, (this, sprite, text, count, rect, flags, color): DrawArgs, ansi: bool) -> Stepped {
    let font = screen.font(this.0)?;
    let (held, charset) = (font.held(), font.desc.kinds[0]);
    // 失敗は 0 を返す。
    if flags.0 & !KNOWN != 0 || (text.get() == 0 && count.0 != 0) {
        return done(0);
    }
    let units = if count.0 == 0 { Vec::new() } else { units_at(screen, text, count, ansi.then_some(charset))? };
    if flags.0 & layout::RTLREADING != 0 || !units.iter().all(|unit| runs::drawable(*unit)) {
        return Err(Halt::Refused(FontCase::UnmeasuredText.into()));
    }
    let bounds = if rect.get() == 0 {
        None
    } else {
        let bytes: [u8; 16] = screen.guest.read(rect)?;
        let mut sides = [0; 4];
        for (side, word) in sides.iter_mut().zip(bytes.as_chunks::<4>().0) {
            *side = i32::from_le_bytes(*word);
        }
        Some(sides)
    };
    let frame = Frame { rect: bounds, flags: flags.0, ..Frame::default() };
    let drawing = Drawing { this: this.0, sprite: sprite.0, rect_at: rect.get(), color: color.0, frame, units: units.clone(), shaped: Shaped::default(), joined: Vec::new() };
    let split = runs::split(&units).ok_or(Halt::Refused(FontCase::UnmeasuredText.into()))?;
    let mut runs = Vec::new();
    for run in &split {
        if run.kind == Kind::Words {
            runs.push([run.start, run.end]);
        }
    }
    let mut asked = units;
    asked.push(u16::from(b' '));
    Ok(Step::Ask(Request::Shape { held, units: asked, runs }, Next::Drawing { drawing: Box::new(drawing) }))
}

/// ID3DXFont::DrawTextW。
pub struct DrawTextW;

impl Function for DrawTextW {
    type Args = DrawArgs;

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Stepped {
        start(screen, args, false)
    }
}

/// ID3DXFont::DrawTextA。
pub struct DrawTextA;

impl Function for DrawTextA {
    type Args = DrawArgs;

    fn begin(screen: &mut Screen<'_>, args: Self::Args) -> Stepped {
        start(screen, args, true)
    }
}

/// 並び `run` に、黒い箱が送り幅をはみ出す字があるか。
fn overhangs(measures: &Measures, run: &runs::Run) -> bool {
    measures.overhangs.get(run.start..run.end).is_some_and(|flags| flags.contains(&true))
}

/// 並び `run` の読み込むものを `rest` に足す。一度に描くなら並び全体、他は置いた字 `found` を一つずつ。
fn push(rest: &mut Vec<Item>, measures: &Measures, run: &runs::Run, found: &[Letter], joined: bool) -> Option<()> {
    if joined {
        rest.push(Item::Whole(Run::new(measures.letters.get(run.start..run.end)?, measures.own.get(run.start..run.end)?)));
        return Some(());
    }
    for letter in found {
        rest.push(Item::Glyph(letter.glyph));
    }
    Some(())
}

/// 寸法を受けた後。字の番号の並びを作り、字を読み込む。
pub(super) fn resume(screen: &mut Screen<'_>, mut drawing: Drawing, reply: &Answered) -> Stepped {
    let unmeasured = || Halt::Refused(FontCase::UnmeasuredText.into());
    let measures = reply.measures.as_ref().ok_or_else(unmeasured)?;
    let (space, letters) = measures.letters.split_last().ok_or_else(unmeasured)?;
    let split = runs::split(&drawing.units).ok_or_else(unmeasured)?;
    drawing.shaped = shape(&split, letters, space.glyph).ok_or_else(unmeasured)?;
    drawing.frame.height = measures.height;
    drawing.frame.tab = measures.average.saturating_mul(8);
    let mut rest = Vec::new();
    for number in 0..split.len() {
        let (run, span) = (split.get(number).ok_or_else(unmeasured)?, drawing.shaped.spans.get(number).ok_or_else(unmeasured)?);
        let joined = run.kind == Kind::Words && overhangs(measures, run);
        push(&mut rest, measures, run, drawing.shaped.letters.get(span.first..span.end).ok_or_else(unmeasured)?, joined).ok_or_else(unmeasured)?;
        drawing.joined.push(joined);
    }
    rest.reverse();
    let this = drawing.this;
    advance(screen, Job { this, rest, finish: Finish::Text(Box::new(drawing)) })
}

/// 字を読み込んだ後。行に分けて、寸法を書くか描き始める。
pub(super) fn lay_out(screen: &mut Screen<'_>, drawing: Drawing) -> Stepped {
    let Drawing { this, sprite, rect_at, color, frame, shaped, joined, .. } = drawing;
    let (shaped, laid) = layout::lay(shaped, &frame).ok_or(Halt::Refused(FontCase::CrashingText.into()))?;
    let answer = laid.answer.cast_unsigned();
    if frame.flags & CALCRECT != 0 {
        if rect_at != 0 {
            let bytes: Vec<u8> = laid.measured().into_iter().flat_map(i32::to_le_bytes).collect();
            screen.guest.write(Va::new(rect_at), &bytes)?;
        }
        return done(answer);
    }
    let atlas = &screen.font(this)?.atlas;
    let loaded = atlas.letters(&shaped, &joined);
    let mut found = quads::quads(&shaped.letters, &laid, &frame, |at| loaded.get(at).copied().flatten());
    found.reverse();
    let emission = Emission { sprite, quads: found, color, answer };
    if sprite != 0 {
        return call_draw(emission);
    }
    let owned = screen.font(this)?.sprite;
    if owned != 0 {
        return own::begin_own(screen, Emission { sprite: owned, ..emission });
    }
    let device = screen.font(this)?.device;
    let mut made = Sprite { device, references: 1, ..Sprite::default() };
    let mut items = lifetime::create_owned();
    items.reverse();
    made.script = items;
    let next = sprite_operation::Next { sprite: 0, after: crate::sprite::calls::After::Nothing, answer: 0 };
    Ok(Step::Ask(Request::Sprite { this, sprite: Box::new(made) }, Next::Sprited { then: Then::Created(Box::new(emission)), inner: next }))
}

/// 値を f32 の半分にしたビット。
fn half(twice: i32) -> Result<u32, Halt> {
    let value = i16::try_from(twice).map_err(|_far| Halt::Refused(FontCase::UnmeasuredText.into()))?;
    Ok((f32::from(value) * 0.5).to_bits())
}

/// Draw の中心と位置の浮動小数点数。
fn points(quad: &Quad) -> Result<[[u32; 3]; 2], Halt> {
    let [center_x, center_y] = quad.center;
    let [x, y] = quad.position;
    Ok([[half(center_x)?, half(center_y)?, 0], [half(x)?, half(y)?, 0]])
}

/// 渡されたスプライトの Draw を一つ呼ぶ。残りが無ければ戻り値を答える。
fn call_draw(mut emission: Emission) -> Stepped {
    let Some(quad) = emission.quads.pop() else { return done(emission.answer) };
    let [center, position] = points(&quad)?;
    let block = |words: &[u32]| Given::Block(words.iter().flat_map(|word| word.to_le_bytes()).collect());
    let args = vec![Given::Value(quad.texture), block(&quad.source.map(i32::cast_unsigned)), block(&center), block(&position), Given::Value(emission.color)];
    let method = Method { object: emission.sprite, slot: DRAW, args, frees: None };
    Ok(Step::Ask(Request::Call(method), Next::Emitting { emission: Box::new(emission) }))
}

/// 渡されたスプライトの Draw が戻った後。失敗したら 0 を返す。
pub(super) fn drawn(emission: Emission, reply: &Answered) -> Stepped {
    if reply.result.cast_signed() < 0 {
        return done(0);
    }
    call_draw(emission)
}
