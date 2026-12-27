//! バッファ オブジェクトの関数 (GL 1.5 と GL_ARB_vertex_buffer_object)。ドライバーのある機械の OpenGL で、wglGetProcAddress から
//! だけ得られる。決まりは [`sake_gl::buffer`]。写すあいだは、中身の写しをプロセスのヒープに置く。

use sake_gl::buffer::{Buffer, Filling, Part, Target};
use sake_gl::context::Context;
use sake_gl::error::GlError;
use sake_gl::memory::{Batches, name_list};
use sake_gl::number::index;
use sake_gl::shared::Shared;
use sake_num::{Absent, OrAbsent as _};

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::{GlEnum, GlInt};
use sake::win::ctx::Ctx;

use super::Opengl32;
use super::lists::read_list;
use super::query::{ask, ask_both};
use super::texnames::words_at;

/// 一度に読む名前の数。
const BATCH: u32 = 1024;

/// glBegin と glEnd の外で、所 `target` に束ねたバッファに `act` を行う。
///
/// # 契約
/// - 拒む: 今の文脈が無ければ `None`。glBegin と glEnd の間は GL_INVALID_OPERATION、知らない所は GL_INVALID_ENUM、何も束ねていなければ GL_INVALID_OPERATION と、`act` の誤りを記録して `None`
/// - 後: `act` の答え @test(sake::guests gl2buffer::the_default_host_matches_windows)
fn bound<T>(ctx: &mut Ctx<'_, '_, Opengl32>, target: u32, act: impl FnOnce(&mut Buffer) -> Result<T, GlError>) -> Option<T> {
    ask_both(ctx, |context: &mut Context, shared: &mut Shared| {
        context.outside()?;
        let name = context.arrays.bound.get(Target::new(target)?);
        act(shared.buffers.named(name)?)
    })
}

/// # 契約
/// - 後: いつも 0。名前を所に束ね、初めての名前は空のバッファになる。知らない所は GL_INVALID_ENUM @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_bind_buffer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name)): (GlEnum, GlEnum)) -> Result<Reply, End> {
    ask_both(ctx, |context, shared| {
        context.outside()?;
        let target = Target::new(target)?;
        shared.buffers.create(name);
        context.arrays.bound.bind(target, name);
        Ok(())
    });
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: いつも 0。使っていない名前を書く。負の数は GL_INVALID_VALUE @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_gen_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), out): (GlInt, Va)) -> Result<Reply, End> {
    let made = ask_both(ctx, |context, shared| {
        context.outside()?;
        shared.buffers.make(count)
    });
    if let Some(made) = made
        && let Err(reply) = ctx.write_or_raise(out, &name_list(&made))?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: いつも 0。名前を消し、今の文脈の束ねと配列の指す先から外し、写していれば写しを返す。負の数は GL_INVALID_VALUE @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_delete_buffers(ctx: &mut Ctx<'_, '_, Opengl32>, (GlInt(count), names): (GlInt, Va)) -> Result<Reply, End> {
    let count = ask(ctx, |context| {
        context.outside()?;
        u32::try_from(count).map_err(|_| GlError::InvalidValue)
    });
    let Some(count) = count else { return Ok(Reply::Return(0)) };
    for batch in (Batches { count, size: BATCH }).split() {
        let names = match words_at(ctx, names, batch)? {
            Ok(names) => names,
            Err(reply) => return Ok(reply),
        };
        let mapped = ask_both(ctx, |context, shared| {
            let mut mapped = Vec::new();
            for &name in names.iter().filter(|&&name| shared.buffers.holds(name)) {
                context.arrays.forget(name);
            }
            for &name in &names {
                mapped.extend(shared.buffers.delete(name));
            }
            Ok(mapped)
        });
        for block in mapped.absent_default(Absent::Unset) {
            ctx.heap_return(block, "バッファの写し")?;
        }
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 後: バッファの名前なら 1。glBegin と glEnd の間と、文脈の無いときは 0 @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_is_buffer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(name),): (GlEnum,)) -> Result<Reply, End> {
    let is_held = ask_both(ctx, |context, shared| {
        context.outside()?;
        Ok(shared.buffers.holds(name))
    });
    Ok(Reply::Return(u32::from(is_held.absent(Absent::Unset, false))))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: いつも 0。束ねたバッファの中身を取り替え、写していれば解く。番地が NULL なら中身は 0 @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_buffer_data(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlInt(size), from, GlEnum(usage)): (GlEnum, GlInt, Va, GlEnum)) -> Result<Reply, End> {
    let Some(size) = bound(ctx, target, |_| Filling { size, usage }.bytes()) else { return Ok(Reply::Return(0)) };
    let data = if from.get() == 0 {
        vec![0; index(size)]
    } else {
        match read_list(ctx, from, size, 1)? {
            Ok(data) => data,
            Err(reply) => return Ok(reply),
        }
    };
    if let Some(Some(block)) = bound(ctx, target, |buffer| Ok(buffer.fill(data, usage))) {
        ctx.heap_return(block, "バッファの写し")?;
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 読めない番地は access violation
/// - 後: いつも 0。中身の一部に書く。はみ出しは GL_INVALID_VALUE、写していれば GL_INVALID_OPERATION @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_buffer_sub_data(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlInt(offset), GlInt(size), from): (GlEnum, GlInt, GlInt, Va)) -> Result<Reply, End> {
    let Some(at) = bound(ctx, target, |buffer| buffer.span(Part { offset, size })) else { return Ok(Reply::Return(0)) };
    let data = match read_list(ctx, from, size.cast_unsigned(), 1)? {
        Ok(data) => data,
        Err(reply) => return Ok(reply),
    };
    bound(ctx, target, |buffer| {
        buffer.write(at, &data);
        Ok(())
    });
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: いつも 0。中身の一部を書き出す。誤りは glBufferSubData と同じで、何も書かない @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_get_buffer_sub_data(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlInt(offset), GlInt(size), out): (GlEnum, GlInt, GlInt, Va)) -> Result<Reply, End> {
    let part = bound(ctx, target, |buffer| buffer.span(Part { offset, size }).map(|at| buffer.data().get(at).map(<[u8]>::to_vec)));
    if let Some(Some(part)) = part
        && let Err(reply) = ctx.write_or_raise(out, &part)?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: いつも 0。束ねたバッファの値を書く。知らない名前は GL_INVALID_ENUM、何も束ねていなければ GL_INVALID_OPERATION で、Windows はどちらも 0 を書く。知らない所と、glBegin と glEnd の間は何も書かない @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_get_buffer_parameter(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), out): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    let known = ask(ctx, |context| {
        context.outside()?;
        Target::new(target)
    });
    if known.is_none() {
        return Ok(Reply::Return(0));
    }
    let value = bound(ctx, target, |buffer| buffer.parameter(name)).absent(Absent::NotFound, 0);
    if let Err(reply) = ctx.write_or_raise(out, &value.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: いつも 0。写しの番地 (写していなければ NULL) を書く @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_get_buffer_pointer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(name), out): (GlEnum, GlEnum, Va)) -> Result<Reply, End> {
    if let Some(at) = bound(ctx, target, |buffer| buffer.pointer(name))
        && let Err(reply) = ctx.write_or_raise(out, &at.to_le_bytes())?
    {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

/// # 契約
/// - 拒む: 写しを置けなければ NULL と GL_OUT_OF_MEMORY
/// - 後: 中身の写しの番地。知らない写し方は GL_INVALID_ENUM、写していれば GL_INVALID_OPERATION で NULL @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_map_buffer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target), GlEnum(access)): (GlEnum, GlEnum)) -> Result<Reply, End> {
    let Some((access, data)) = bound(ctx, target, |buffer| Ok((buffer.mappable(access)?, buffer.data().to_vec()))) else { return Ok(Reply::Return(0)) };
    let size = u32::try_from(data.len()).map_err(|_| super::state("バッファの大きさ"))?;
    let Some(block) = ctx.heap_alloc(size)? else {
        ask(ctx, |_| Err::<(), _>(GlError::OutOfMemory));
        return Ok(Reply::Return(0));
    };
    if let Err(reply) = ctx.write_or_raise(Va::new(block), &data)? {
        return Ok(reply);
    }
    bound(ctx, target, |buffer| {
        buffer.map(access, block);
        Ok(())
    });
    Ok(Reply::Return(block))
}

/// # 契約
/// - 拒む: 写しを読めなければ access violation
/// - 後: 写しの中身を取り込んで 1。写していなければ GL_INVALID_OPERATION で 0 @test(sake::guests gl2buffer::the_default_host_matches_windows)
pub(super) fn gl_unmap_buffer(ctx: &mut Ctx<'_, '_, Opengl32>, (GlEnum(target),): (GlEnum,)) -> Result<Reply, End> {
    let Some((block, size)) = bound(ctx, target, |buffer| Ok((buffer.mapping()?, buffer.data().len()))) else { return Ok(Reply::Return(0)) };
    let size = u32::try_from(size).map_err(|_| super::state("バッファの大きさ"))?;
    let data = match read_list(ctx, Va::new(block), size, 1)? {
        Ok(data) => data,
        Err(reply) => return Ok(reply),
    };
    bound(ctx, target, |buffer| {
        buffer.unmap(&data);
        Ok(())
    });
    ctx.heap_return(block, "バッファの写し")?;
    Ok(Reply::Return(1))
}
