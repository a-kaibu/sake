//! ID3DXFont の DrawTextA と DrawTextW。
//!
//! 文字を読み、字を読み込み、行に分けて、渡されたスプライトの Draw を呼ぶ。スプライトが無ければ自分のスプライトを作って
//! Begin(D3DXSPRITE_ALPHABLEND) と End で挟む (guest/d3dxdraw.golden)。

use sake_kernel32_core::codepage::{self, CodePage};
use sake_save::Save;
use sake_winapi::args::{ComObject, Color, Flags, Number};
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, Step};

use super::load::{Finish, Job, advance};
use super::{Answered, FontCase, Function, Next, Request, Screen, Stepped, done};
use crate::font::text::layout::{self, CALCRECT, Frame, KNOWN, Letter, Shaped};
use crate::font::text::quads::{self, Quad};
use crate::font::text::{runs, shape};
use crate::sprite::operation::drawing::{self, Queued};
use crate::sprite::operation::object::Release as SpriteRelease;
use crate::sprite::operation::{self as sprite_operation, Begun, Given, Method, script};
use crate::sprite::geometry::Source;
use crate::sprite::calls::lifetime;
use crate::sprite::{Modes, Sprite};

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
    /// 渡した文字ごとの字の番号と送り幅。
    pub letters: Vec<Letter>,
    /// tmHeight。
    pub height: i32,
    /// tmAveCharWidth。
    pub average: i32,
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

/// 自分のスプライトの呼び出しの列が終わった後。
#[derive(Clone, Debug, Default, Save)]
pub enum Then {
    /// S_OK を答える。
    #[default]
    Done,
    /// 作ったスプライトの Begin をする。
    Created(Box<Emission>),
    /// 次の Draw を積む。
    Queued(Box<Emission>),
    /// End の後に `answer` を答える。
    Ended {
        /// DrawText の戻り値。
        answer: u32,
    },
    /// スプライトを解放した後、テクスチャを Release する。
    Released {
        /// 残りのテクスチャ (後ろから)。
        textures: Vec<u32>,
    },
}

/// 装置を失う知らせと戻った知らせ。
#[derive(Clone, Copy, Debug)]
pub enum Notice {
    /// OnLostDevice。
    Lost,
    /// OnResetDevice。
    Reset,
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
    let drawing = Drawing { this: this.0, sprite: sprite.0, rect_at: rect.get(), color: color.0, frame, units: units.clone(), shaped: Shaped::default() };
    let mut asked = units;
    asked.push(u16::from(b' '));
    Ok(Step::Ask(Request::Shape { held, units: asked }, Next::Drawing { drawing: Box::new(drawing) }))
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

/// 寸法を受けた後。字の番号の並びを作り、字を読み込む。
pub(super) fn resume(screen: &mut Screen<'_>, mut drawing: Drawing, reply: &Answered) -> Stepped {
    let unmeasured = || Halt::Refused(FontCase::UnmeasuredText.into());
    let measures = reply.measures.as_ref().ok_or_else(unmeasured)?;
    let (space, letters) = measures.letters.split_last().ok_or_else(unmeasured)?;
    let split = runs::split(&drawing.units).ok_or_else(unmeasured)?;
    drawing.shaped = shape(&split, letters, space.glyph).ok_or_else(unmeasured)?;
    drawing.frame.height = measures.height;
    drawing.frame.tab = measures.average.saturating_mul(8);
    let rest = drawing.shaped.letters.iter().rev().map(|letter| letter.glyph).collect();
    let this = drawing.this;
    advance(screen, Job { this, rest, finish: Finish::Text(Box::new(drawing)) })
}

/// 字を読み込んだ後。行に分けて、寸法を書くか描き始める。
pub(super) fn lay_out(screen: &mut Screen<'_>, drawing: Drawing) -> Stepped {
    let Drawing { this, sprite, rect_at, color, frame, shaped, .. } = drawing;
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
    let mut found = quads::quads(&shaped.letters, &laid, &frame, |glyph| atlas.loaded.get(&glyph).copied());
    found.reverse();
    let emission = Emission { sprite, quads: found, color, answer };
    if sprite != 0 {
        return call_draw(emission);
    }
    let owned = screen.font(this)?.sprite;
    if owned != 0 {
        return begin_own(screen, Emission { sprite: owned, ..emission });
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

/// 自分のスプライトを呼ぶための状態。
fn sprite_screen<'a>(screen: &'a mut Screen<'_>) -> sprite_operation::Screen<'a> {
    sprite_operation::Screen { sprites: screen.sprites, guest: screen.guest.reborrow(), floats: screen.floats }
}

/// 自分のスプライトの呼び出しの一手。
fn drive(screen: &mut Screen<'_>, then: Then, step: Step<sprite_operation::Request, sprite_operation::Next>) -> Stepped {
    match step {
        Step::Done(answer) => after(screen, then, answer.value),
        Step::Ask(sprite_operation::Request::Call(method), inner) => Ok(Step::Ask(Request::Call(method), Next::Sprited { then, inner })),
        Step::Ask(sprite_operation::Request::Create(_), _) => Err(Halt::Refused(FontCase::NoTexture.into())),
    }
}

/// 自分のスプライトの関数を一つ始める。
fn run(screen: &mut Screen<'_>, then: Then, begin: impl FnOnce(&mut sprite_operation::Screen<'_>) -> Result<Begun, Halt>) -> Stepped {
    let begun = begin(&mut sprite_screen(screen))?;
    match begun {
        Begun::Answer(value) => after(screen, then, value),
        Begun::Run { sprite, answer } => {
            let step = script::advance(screen.sprites, script::Turn { sprite, answer });
            drive(screen, then, step)
        }
    }
}

/// 呼び出しの戻った後、自分のスプライトの続きを進める。
pub(super) fn sprited(screen: &mut Screen<'_>, then: Then, inner: sprite_operation::Next, reply: &Answered) -> Stepped {
    let back = sprite_operation::Answered { result: reply.result, contents: reply.contents.clone() };
    let step = script::resume(sprite_screen(screen), inner, &back)?;
    drive(screen, then, step)
}

fn begin_own(screen: &mut Screen<'_>, emission: Emission) -> Stepped {
    let sprite = emission.sprite;
    run(screen, Then::Queued(Box::new(emission)), |screen| <drawing::Begin as sprite_operation::Function>::begin(screen, (ComObject(sprite), Flags(Modes::ALPHA_BLEND))))
}

/// 自分のスプライトに次の Draw を積むか、End する。
fn queue_next(screen: &mut Screen<'_>, mut emission: Emission) -> Stepped {
    let sprite = emission.sprite;
    let Some(quad) = emission.quads.pop() else {
        let answer = emission.answer;
        return run(screen, Then::Ended { answer }, |screen| <drawing::End as sprite_operation::Function>::begin(screen, (ComObject(sprite),)));
    };
    let [center, position] = points(&quad)?;
    let [left, top, right, bottom] = quad.source;
    let given = Queued { texture: quad.texture, source: Some(Source { left, top, right, bottom }), center, position, color: emission.color };
    run(screen, Then::Queued(Box::new(emission)), |screen| drawing::queue(screen, sprite, given))
}

/// 自分のスプライトの呼び出しの列が終わった。`value` は列の答え。
fn after(screen: &mut Screen<'_>, then: Then, value: u32) -> Stepped {
    match then {
        Then::Done => done(value),
        Then::Created(emission) => {
            let sprite = screen.sprites.newest;
            begin_own(screen, Emission { sprite, ..*emission })
        }
        Then::Queued(emission) => queue_next(screen, *emission),
        Then::Ended { answer } => done(answer),
        Then::Released { textures } => released(screen, textures, 0),
    }
}

/// 自分のスプライトと、テクスチャを順に Release する。
pub(super) fn released(screen: &mut Screen<'_>, mut textures: Vec<u32>, sprite: u32) -> Stepped {
    if sprite != 0 {
        return run(screen, Then::Released { textures }, |screen| <SpriteRelease as sprite_operation::Function>::begin(screen, (ComObject(sprite),)));
    }
    let Some(object) = textures.pop() else { return done(0) };
    let method = Method { object, slot: RELEASE, args: Vec::new(), frees: None };
    Ok(Step::Ask(Request::Call(method), Next::Released { textures, sprite: 0 }))
}

/// 自分のスプライトがあれば、装置を失ったか戻ったことを伝える。
pub(super) fn notice(screen: &mut Screen<'_>, sprite: u32, notice: Notice) -> Stepped {
    if sprite == 0 {
        return done(0);
    }
    run(screen, Then::Done, |screen| match notice {
        Notice::Lost => <drawing::OnLostDevice as sprite_operation::Function>::begin(screen, (ComObject(sprite),)),
        Notice::Reset => <drawing::OnResetDevice as sprite_operation::Function>::begin(screen, (ComObject(sprite),)),
    })
}
