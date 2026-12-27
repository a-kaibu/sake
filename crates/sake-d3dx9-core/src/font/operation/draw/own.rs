//! DrawText が自分のスプライトを呼ぶ列: 作成、Begin、Draw を積んで End、装置の知らせ、Release。

use sake_save::Save;
use sake_winapi::args::{ComObject, Flags};
use sake_winapi::step::{Halt, Step};

use super::{Emission, RELEASE, points};
use crate::font::operation::{Answered, FontCase, Next, Request, Screen, Stepped, done};
use crate::sprite::Modes;
use crate::sprite::geometry::Source;
use crate::sprite::operation::drawing::{self, Queued};
use crate::sprite::operation::object::Release as SpriteRelease;
use crate::sprite::operation::{self as sprite_operation, Begun, Method, script};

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
pub(in crate::font::operation) fn sprited(screen: &mut Screen<'_>, then: Then, inner: sprite_operation::Next, reply: &Answered) -> Stepped {
    let back = sprite_operation::Answered { result: reply.result, contents: reply.contents.clone() };
    let step = script::resume(sprite_screen(screen), inner, &back)?;
    drive(screen, then, step)
}

/// 自分のスプライトを Begin(D3DXSPRITE_ALPHABLEND) する。
pub(super) fn begin_own(screen: &mut Screen<'_>, emission: Emission) -> Stepped {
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
pub(in crate::font::operation) fn released(screen: &mut Screen<'_>, mut textures: Vec<u32>, sprite: u32) -> Stepped {
    if sprite != 0 {
        return run(screen, Then::Released { textures }, |screen| <SpriteRelease as sprite_operation::Function>::begin(screen, (ComObject(sprite),)));
    }
    let Some(object) = textures.pop() else { return done(0) };
    let method = Method { object, slot: RELEASE, args: Vec::new(), frees: None };
    Ok(Step::Ask(Request::Call(method), Next::Released { textures, sprite: 0 }))
}

/// 自分のスプライトがあれば、装置を失ったか戻ったことを伝える。
pub(in crate::font::operation) fn notice(screen: &mut Screen<'_>, sprite: u32, notice: Notice) -> Stepped {
    if sprite == 0 {
        return done(0);
    }
    run(screen, Then::Done, |screen| match notice {
        Notice::Lost => <drawing::OnLostDevice as sprite_operation::Function>::begin(screen, (ComObject(sprite),)),
        Notice::Reset => <drawing::OnResetDevice as sprite_operation::Function>::begin(screen, (ComObject(sprite),)),
    })
}
