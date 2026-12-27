//! IStream の方法。

use super::*;

/// IStream::QueryInterface。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`、IMarshal と IAgileObject (別のオブジェクトを返す) と NULL の出力先は `Unsupported`。読めない IID と書けない出力先はアクセス違反の答え
/// - 後: IUnknown・ISequentialStream・IStream は参照を一つ増やし、同じポインタを書いて S_OK。他は NULL を書いて E_NOINTERFACE @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, Va)) -> Result<Reply, End>)]
pub(super) fn query_interface(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, iid, out): (ComObject, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::QueryInterface";
    stream(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, ShlwapiCase::NullStreamOut));
    }
    let wanted = match ctx.read_or_raise::<[u8; 16]>(iid)? {
        Ok(wanted) => wanted,
        Err(raise) => return Ok(raise),
    };
    let (found, answer) = match face(&wanted) {
        Face::Same => {
            ctx.dll_mut().memory.streams.counted_add(this.0)?;
            (this.0, S_OK)
        }
        Face::Marshaled => return Err(unsupported(API, ShlwapiCase::MarshaledStream)),
        Face::Unknown => (0, E_NOINTERFACE),
    };
    Ok(Reply::after(put_optional(ctx, out.get(), &[found])?, Reply::Return(answer)))
}

/// IStream::AddRef。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。数があふれれば `Limit`
/// - 後: 参照を一つ増やし、増やした後の数 @test(sake::guests memstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 参照を増やせずに止まる
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn add_ref(ctx: &mut Ctx<'_, '_, Shlwapi>, (this,): (ComObject,)) -> Result<Reply, End> {
    stream(ctx, "IStream::AddRef", this.0)?;
    Ok(Reply::Return(ctx.dll_mut().memory.streams.counted_add(this.0)?))
}

/// IStream::Release。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 参照を一つ減らした残り。0 なら流れを消し、中身を分け合う最後の流れなら中身のブロックも返す @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn release(ctx: &mut Ctx<'_, '_, Shlwapi>, (this,): (ComObject,)) -> Result<Reply, End> {
    stream(ctx, "IStream::Release", this.0)?;
    let (left, last) = ctx.dll_mut().memory.streams.counted_release(this.0)?;
    if let Some(id) = last {
        let memory = &mut ctx.dll_mut().memory;
        memory.positions.remove(&this.0);
        let shared = memory.data.get_mut(&id).ok_or(state("メモリの流れの中身"))?;
        match released(shared.sharers).ok_or(state("分け合う流れの無い中身"))? {
            Released::Left(left) => shared.sharers = left.get(),
            Released::Last => {
                let block = shared.block;
                memory.data.remove(&id);
                ctx.heap_return(block, "メモリの流れのブロック")?;
            }
        }
        ctx.free_com_object(this.0)?;
    }
    Ok(Reply::Return(left))
}

/// IStream::Read。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。書けない出力先はアクセス違反の答え
/// - 後: 今の位置から [`Cursor::readable`] のバイトを写して位置を進め、数を NULL でない出力先に書く。頼んだ数が 0 でなく何も読めなければ S_FALSE、他は S_OK @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn read(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    let bytes = take_bytes(ctx, "IStream::Read", this.0, count.0)?;
    if !bytes.is_empty()
        && let Err(raise) = ctx.write_or_raise(buffer, &bytes)?
    {
        return Ok(raise);
    }
    let got = u32::try_from(bytes.len()).map_err(|_| state("読んだ数"))?;
    let answer = if count.0 != 0 && got == 0 { S_FALSE } else { S_OK };
    Ok(Reply::after(put_optional(ctx, done.get(), &[got])?, Reply::Return(answer)))
}

/// IStream::Write。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。読めない元と取れないヒープは `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: [`append`] で書き、書いた数を NULL でない出力先に書いて S_OK @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, DataLength, Va)) -> Result<Reply, End>)]
pub(super) fn write(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, buffer, count, done): (ComObject, Va, DataLength, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Write";
    let bytes = contents(ctx, API, buffer.get(), count.0)?;
    append(ctx, API, this.0, &bytes)?;
    Ok(Reply::after(put_optional(ctx, done.get(), &[count.0])?, Reply::Return(S_OK)))
}

/// IStream::Seek。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。書けない出力先はアクセス違反の答え
/// - 後: [`Cursor::sought`] の位置へ動かし、NULL でない出力先に 64 ビットで書いて S_OK。失敗は動かさず何も書かない @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End>)]
pub(super) fn seek(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, by, _above, origin, out): (ComObject, Offset, Offset, SeekOrigin, Va)) -> Result<Reply, End> {
    let now = stream(ctx, "IStream::Seek", this.0)?;
    match now.cursor().sought(Seek { by: by.0, origin: origin.0 }) {
        Ok(position) => {
            ctx.dll_mut().memory.positions.insert(this.0, position);
            Ok(Reply::after(put_optional(ctx, out.get(), &[position, 0])?, Reply::Return(S_OK)))
        }
        Err(answer) => Ok(Reply::Return(answer)),
    }
}

/// IStream::SetSize。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。取れないヒープは `Unsupported`
/// - 後: 長さを下の 32 ビットの数にして S_OK。位置は変えない @test(sake::guests memstream::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`resize`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, DataLength, Offset)) -> Result<Reply, End>)]
pub(super) fn set_size(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, size, _above): (ComObject, DataLength, Offset)) -> Result<Reply, End> {
    const API: &str = "IStream::SetSize";
    let now = stream(ctx, API, this.0)?;
    resize(ctx, API, now.id, size.0)?;
    Ok(Reply::Return(S_OK))
}

/// IStream::CopyTo。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`。この流れでないか自分自身の行き先、長さを越えた位置から写す数、取れないヒープは `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: 今の位置から [`Cursor::copyable`] のバイトを行き先の今の位置に書き、二つの位置を進め、数を NULL でない出力先に 64 ビットで書いて S_OK @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, DataLength, Offset, Va, Va)) -> Result<Reply, End>)]
pub(super) fn copy_to(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, target, count, above, read_out, written_out): (ComObject, Va, DataLength, Offset, Va, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::CopyTo";
    let now = stream(ctx, API, this.0)?;
    if target.get() == this.0 || ctx.dll().memory.streams.counted_value(target.get()).is_none() {
        return Err(unsupported(API, ShlwapiCase::OtherCopyTarget));
    }
    let count = now.cursor().copyable(Asked { count: count.0, above: above.0 }).ok_or(unsupported(API, ShlwapiCase::CopyBeyondStream))?;
    let bytes = take_bytes(ctx, API, this.0, count)?;
    append(ctx, API, target.get(), &bytes)?;
    let done = [u32::try_from(bytes.len()).map_err(|_| state("写した数"))?, 0];
    if let Err(raise) = put_optional(ctx, read_out.get(), &done)? {
        return Ok(raise);
    }
    Ok(Reply::after(put_optional(ctx, written_out.get(), &done)?, Reply::Return(S_OK)))
}

/// IStream::Commit。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず S_OK @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Flags)) -> Result<Reply, End>)]
pub(super) fn commit(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, _flags): (ComObject, Flags)) -> Result<Reply, End> {
    stream(ctx, "IStream::Commit", this.0)?;
    Ok(Reply::Return(Plain::Commit.answer()))
}

/// IStream::Revert。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず E_NOTIMPL @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject,)) -> Result<Reply, End>)]
pub(super) fn revert(ctx: &mut Ctx<'_, '_, Shlwapi>, (this,): (ComObject,)) -> Result<Reply, End> {
    stream(ctx, "IStream::Revert", this.0)?;
    Ok(Reply::Return(Plain::Revert.answer()))
}

/// IStream::LockRegion。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず E_NOTIMPL @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End>)]
pub(super) fn lock_region(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, _at, _at_above, _size, _size_above, _kind): (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End> {
    stream(ctx, "IStream::LockRegion", this.0)?;
    Ok(Reply::Return(Plain::LockRegion.answer()))
}

/// IStream::UnlockRegion。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`
/// - 後: 何もせず E_NOTIMPL @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End>)]
pub(super) fn unlock_region(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, _at, _at_above, _size, _size_above, _kind): (ComObject, Offset, Offset, DataLength, Offset, Flags)) -> Result<Reply, End> {
    stream(ctx, "IStream::UnlockRegion", this.0)?;
    Ok(Reply::Return(Plain::UnlockRegion.answer()))
}

/// IStream::Stat。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`、NULL の出力先は `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: STATSTG に、STGTY_STREAM・長さ・STGM_READWRITE と、他は 0 (名前は NULL) を書いて S_OK。旗は見ない @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va, Flags)) -> Result<Reply, End>)]
pub(super) fn stat(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, out, _flags): (ComObject, Va, Flags)) -> Result<Reply, End> {
    const API: &str = "IStream::Stat";
    let now = stream(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, ShlwapiCase::NullStreamOut));
    }
    let words = [0, STGTY_STREAM, now.data.length, 0, 0, 0, 0, 0, 0, 0, STGM_READWRITE, 0, 0, 0, 0, 0, 0, 0];
    Ok(Reply::after(put_optional(ctx, out.get(), &words)?, Reply::Return(S_OK)))
}

/// IStream::Clone。
///
/// # 契約
/// - 拒む: この流れでないポインタなら `End`、NULL の出力先は `Unsupported`。書けない出力先はアクセス違反の答え
/// - 後: 同じ中身を分け合い同じ位置の、参照 1 の流れを書いて S_OK @test(sake::guests memstream::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Shlwapi>, (ComObject, Va)) -> Result<Reply, End>)]
pub(super) fn twin(ctx: &mut Ctx<'_, '_, Shlwapi>, (this, out): (ComObject, Va)) -> Result<Reply, End> {
    const API: &str = "IStream::Clone";
    let now = stream(ctx, API, this.0)?;
    if out.get() == 0 {
        return Err(unsupported(API, ShlwapiCase::NullStreamOut));
    }
    let other = open(ctx, API, now.id, now.position)?;
    Ok(Reply::after(put_optional(ctx, out.get(), &[other])?, Reply::Return(S_OK)))
}
