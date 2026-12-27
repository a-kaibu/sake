//! フレームバッファーとレンダーバッファーの関数。誤りは文脈に残し、結果は 0。今の文脈が無ければ何もしない。

use sake_mem::guest::Va;
use sake_winapi::args::{GlEnum, GlInt};
use sake_winapi::guest::Guest;
use sake_winapi::step::{Answer, Halt};

use sake_geom::Size;
use sake_num::{Absent, OrAbsent as _};

use super::{Asked, Attaching, Binding, Framebuffers, Status, target};
use crate::context::Context;
use crate::error::GlError;
use crate::memory::name_list;
use crate::shared::Shared;

#[cfg(test)]
mod tests;

/// 関数の借りる状態。
pub struct Fbo<'a> {
    /// 今の文脈と、組で共にするもの。
    pub current: Option<(&'a mut Context, &'a mut Shared)>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl Fbo<'_> {
    /// glBegin と glEnd の外で `act` を行う。誤りは文脈に残して `None`。
    fn act<T>(&mut self, act: impl FnOnce(&mut Context, &mut Shared) -> Result<T, GlError>) -> Option<T> {
        let (context, shared) = self.current.as_mut()?;
        let done = context.outside().and_then(|()| act(context, shared));
        match done {
            Ok(done) => Some(done),
            Err(error) => {
                context.record(error);
                None
            }
        }
    }

    /// 番地 `from` の名前を `count` 個読む。
    fn names(&mut self, count: i32, from: Va) -> Result<Option<Vec<u32>>, Halt> {
        let Some(count) = self.act(|_, _| u32::try_from(count).map_err(|_| GlError::InvalidValue)) else { return Ok(None) };
        let mut names = Vec::new();
        for at in (from.get()..).step_by(4).take(crate::number::index(count)) {
            names.push(u32::from_le_bytes(self.guest.read::<4>(Va::new(at))?));
        }
        Ok(Some(names))
    }

    /// 答えがあれば番地 `out` へ書く。
    fn put(&mut self, out: Va, bytes: Option<Vec<u8>>) -> Result<Answer, Halt> {
        if let Some(bytes) = bytes {
            self.guest.write(out, &bytes)?;
        }
        Ok(Answer::new(0))
    }
}

/// `glGenFramebuffers(n, framebuffers)`。
///
/// # 契約
/// - 後: [`Framebuffers::make`] の名前を書く @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn gen_framebuffers(mut state: Fbo<'_>, (GlInt(count), out): (GlInt, Va)) -> Result<Answer, Halt> {
    let made = state.act(|context, _| context.framebuffers.make(count));
    state.put(out, made.map(|made| name_list(&made)))
}

/// `glDeleteFramebuffers(n, framebuffers)`。
///
/// # 契約
/// - 後: [`Framebuffers::delete`] の通り @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn delete_framebuffers(mut state: Fbo<'_>, (GlInt(count), from): (GlInt, Va)) -> Result<Answer, Halt> {
    if let Some(names) = state.names(count, from)? {
        state.act(|context, _| {
            context.framebuffers.delete(&names);
            Ok(())
        });
    }
    Ok(Answer::new(0))
}

/// `glBindFramebuffer(target, framebuffer)`。
///
/// # 契約
/// - 後: [`Framebuffers::bind`] の通り @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn bind_framebuffer(mut state: Fbo<'_>, (GlEnum(word), GlEnum(name)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.act(|context, _| context.framebuffers.bind(Binding { target: word, name }));
    Ok(Answer::new(0))
}

/// `glIsFramebuffer(framebuffer)`。
///
/// # 契約
/// - 後: 結んだことのある名前なら 1 @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn is_framebuffer(mut state: Fbo<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    let held = state.act(|context, _| Ok(context.framebuffers.holds(name)));
    Ok(Answer::new(u32::from(held == Some(true))))
}

/// `glCheckFramebufferStatus(target)`。
///
/// # 契約
/// - 後: ウィンドウは GL_FRAMEBUFFER_COMPLETE。知らない相手は 0 @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn check_status(mut state: Fbo<'_>, (GlEnum(word),): (GlEnum,)) -> Result<Answer, Halt> {
    let status = state.act(|context, shared| {
        target(word)?;
        let status = match context.framebuffers.current() {
            Some(held) => held.status(shared),
            None => Status::Complete,
        };
        Ok(status.word())
    });
    Ok(Answer::new(status.absent(Absent::Declined, 0)))
}

/// `glFramebufferTexture2D(target, attachment, textarget, texture, level)`。
///
/// # 契約
/// - 後: [`Framebuffers::attach_texture`] の通り @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn texture_2d(mut state: Fbo<'_>, (GlEnum(word), GlEnum(point), GlEnum(face), GlEnum(name), GlInt(level)): (GlEnum, GlEnum, GlEnum, GlEnum, GlInt)) -> Result<Answer, Halt> {
    state.act(|context, shared| context.framebuffers.attach_texture(shared, Attaching { target: word, point, kind: face, name }, level));
    Ok(Answer::new(0))
}

/// `glFramebufferRenderbuffer(target, attachment, renderbuffertarget, renderbuffer)`。
///
/// # 契約
/// - 後: [`Framebuffers::attach_renderbuffer`] の通り @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn framebuffer_renderbuffer(mut state: Fbo<'_>, (GlEnum(word), GlEnum(point), GlEnum(kind), GlEnum(name)): (GlEnum, GlEnum, GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.act(|context, shared| context.framebuffers.attach_renderbuffer(shared, Attaching { target: word, point, kind, name }));
    Ok(Answer::new(0))
}

/// `glGetFramebufferAttachmentParameteriv(target, attachment, pname, params)`。
///
/// # 契約
/// - 後: [`Framebuffers::parameter`] の値を書く。誤りなら書かない @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn attachment_parameter(mut state: Fbo<'_>, (GlEnum(word), GlEnum(point), GlEnum(pname), out): (GlEnum, GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|context, _| context.framebuffers.parameter(Asked { target: word, point, pname }));
    state.put(out, value.map(|value| value.to_le_bytes().to_vec()))
}

/// `glGenRenderbuffers(n, renderbuffers)`。
///
/// # 契約
/// - 後: 組のレンダーバッファーの名前を書く @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn gen_renderbuffers(mut state: Fbo<'_>, (GlInt(count), out): (GlInt, Va)) -> Result<Answer, Halt> {
    let made = state.act(|_, shared| shared.renderbuffers.make(count));
    state.put(out, made.map(|made| name_list(&made)))
}

/// `glDeleteRenderbuffers(n, renderbuffers)`。
///
/// # 契約
/// - 後: 名前を消し、結び先と結んでいるフレームバッファーから外す @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn delete_renderbuffers(mut state: Fbo<'_>, (GlInt(count), from): (GlInt, Va)) -> Result<Answer, Halt> {
    if let Some(names) = state.names(count, from)? {
        state.act(|context, shared| {
            shared.renderbuffers.delete(&names);
            context.framebuffers.forget_renderbuffers(&names);
            Ok(())
        });
    }
    Ok(Answer::new(0))
}

/// `glBindRenderbuffer(target, renderbuffer)`。
///
/// # 契約
/// - 後: 名前のものを作って結ぶ @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn bind_renderbuffer(mut state: Fbo<'_>, (GlEnum(word), GlEnum(name)): (GlEnum, GlEnum)) -> Result<Answer, Halt> {
    state.act(|context, shared| {
        shared.renderbuffers.create(Binding { target: word, name })?;
        context.framebuffers.renderbuffer = name;
        Ok(())
    });
    Ok(Answer::new(0))
}

/// `glIsRenderbuffer(renderbuffer)`。
///
/// # 契約
/// - 後: 結んだことのある名前なら 1 @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn is_renderbuffer(mut state: Fbo<'_>, (GlEnum(name),): (GlEnum,)) -> Result<Answer, Halt> {
    let held = state.act(|_, shared| Ok(shared.renderbuffers.holds(name)));
    Ok(Answer::new(u32::from(held == Some(true))))
}

/// 結んでいるレンダーバッファーの名前。`word` は GL_RENDERBUFFER。
const fn bound(context: &Context, word: u32) -> Result<u32, GlError> {
    if word != super::RENDERBUFFER {
        return Err(GlError::InvalidEnum);
    }
    let Framebuffers { renderbuffer, .. } = context.framebuffers;
    Ok(renderbuffer)
}

/// `glRenderbufferStorage(target, internalformat, width, height)`。
///
/// # 契約
/// - 後: 結んでいるものを作り直す。結んでいなければ GL_INVALID_OPERATION @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn renderbuffer_storage(mut state: Fbo<'_>, (GlEnum(word), GlEnum(internal), GlInt(width), GlInt(height)): (GlEnum, GlEnum, GlInt, GlInt)) -> Result<Answer, Halt> {
    state.act(|context, shared| {
        let name = bound(context, word)?;
        shared.renderbuffers.get_mut(name).ok_or(GlError::InvalidOperation)?.store(internal, Size { width, height })
    });
    Ok(Answer::new(0))
}

/// `glGetRenderbufferParameteriv(target, pname, params)`。
///
/// # 契約
/// - 後: 結んでいるものの値を書く。誤りなら書かない @test(sake::guests gl2frame::the_default_host_matches_windows)
pub fn renderbuffer_parameter(mut state: Fbo<'_>, (GlEnum(word), GlEnum(pname), out): (GlEnum, GlEnum, Va)) -> Result<Answer, Halt> {
    let value = state.act(|context, shared| {
        let name = bound(context, word)?;
        shared.renderbuffers.get(name).ok_or(GlError::InvalidOperation)?.parameter(pname)
    });
    state.put(out, value.map(|value| value.to_le_bytes().to_vec()))
}
