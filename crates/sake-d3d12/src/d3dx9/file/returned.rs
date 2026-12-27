//! 呼んだ方法の戻りを受けて、次の段へ進む。

use super::*;

/// 画像から段を書いた後。次の段か次の面を画像から書くか、一つ上の段から作るか、仕上げる。
pub(super) fn after_picture(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    // 段の数はテクスチャに聞かず、作ったときの大きさから数える。
    let count = rules::level_count(job.made.mips, Size { width: job.made.width, height: job.made.height });
    let level = job.level.saturating_add(1);
    if level < count {
        let Ok((found, _)) = picture(ctx, job.ask, Place { face: job.face, level: job.level })? else { return Err(unsupported(NAME, D3dx9Case::UnreadableImage)) };
        let unfiltered = MipFilter::read(found, job.ask.mip_filter).filter == 0;
        if found.mips <= 1 && unfiltered && found.file == FileFormat::Dds {
            return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
        }
        if found.mips > 1 || unfiltered {
            return surface_level(ctx, Job { level, ..job }, job.made.written(), level, Step::Surface);
        }
    }
    // 立方体は、六つの面を画像から書き終えてから下の段を作る。
    let face = job.face.saturating_add(1);
    if job.ask.shape == Shape::Cube && face < FACES {
        return surface_level(ctx, Job { face, level: 0, ..job }, job.made.written(), 0, Step::Surface);
    }
    if level >= count {
        return complete(ctx, job);
    }
    plain(ctx, job.made.written(), GET_TYPE, Step::Kind, Job { face: 0, loaded: job.level, ..job })
}

/// 画素を書き終えた後。写しがあれば送り、ポインタを書いて答える。
pub(super) fn complete(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    if job.made.staging != 0 {
        let args = vec![Arg::Value(job.made.staging), Arg::Value(job.made.target)];
        return invoke(ctx, job.ask.device, UPDATE_TEXTURE, args, Job { step: Step::Updated, ..job });
    }
    deliver(ctx, job)
}

pub(super) fn deliver(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job) -> Result<Reply, End> {
    Ok(Reply::after(ctx.write_or_raise(job.ask.out, &job.made.target.to_le_bytes())?, Reply::Return(0)))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
pub(in crate::d3dx9) fn returned(ctx: &mut Ctx<'_, '_, D3dx9>, job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let succeeded = result.cast_signed() >= 0;
    let surface = job.surface.object;
    let upper = job.upper.object;
    match job.step {
        Step::Pool if succeeded => {
            let found = word(contents, 1, 0)?;
            plain(ctx, found, RELEASE, Step::PoolReleased, job)
        }
        Step::Pool => begin(ctx, job.ask),
        Step::PoolReleased => begin(ctx, Ask { pool: POOL_DEFAULT, ..job.ask }),
        Step::Staged => {
            if !succeeded {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredStaging));
            }
            let made = Made { staging: word(contents, 0, 0)?, ..job.made };
            surface_level(ctx, Job { made, ..job }, made.written(), 0, Step::Surface)
        }
        Step::Surface => {
            let object = word(contents, 0, 0)?;
            describe(ctx, Job { surface: Surface { object, ..Surface::default() }, ..job }, object, Step::Described)
        }
        Step::Described => {
            let job = Job { surface: described(job.ask.shape, job.surface, contents)?, ..job };
            lock(ctx, job, surface, NOSYSLOCK, Step::Locked)
        }
        Step::Locked => {
            let job = Job { surface: locked(job.ask.shape, job.surface, succeeded, contents)?, ..job };
            plain(ctx, surface, ADD_REF, Step::Held, job)
        }
        Step::Held => {
            let answer = match paint_picture(ctx, job)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            unlock(ctx, Job { answer, ..job }, surface, Step::Unlocked)
        }
        Step::Unlocked => plain(ctx, surface, RELEASE, Step::Released, job),
        Step::Released => plain(ctx, surface, RELEASE, Step::Dropped, job),
        Step::Dropped if job.answer != 0 => plain(ctx, job.made.target, RELEASE, Step::Abandoned, job),
        Step::Dropped => after_picture(ctx, job),
        Step::Kind => plain(ctx, job.made.written(), GET_LEVEL_COUNT, Step::Count, job),
        Step::Count => surface_level(ctx, Job { levels: result, ..job }, job.made.written(), job.level, Step::Base),
        Step::Base => {
            let upper = Surface { object: word(contents, 0, 0)?, ..Surface::default() };
            let level = job.level.saturating_add(1);
            surface_level(ctx, Job { upper, level, ..job }, job.made.written(), level, Step::Lower)
        }
        Step::Lower => {
            let object = word(contents, 0, 0)?;
            let job = Job { surface: Surface { object, ..Surface::default() }, ..job };
            // 立体の段は GetDesc を、上の段、下の段の順に一度ずつ呼ぶ (guest/d3dxtexcube.golden)。
            if job.ask.shape == Shape::Volume {
                return describe(ctx, job, upper, Step::UpperAgain);
            }
            describe(ctx, job, object, Step::LowerDescribed)
        }
        Step::LowerDescribed => describe(ctx, Job { surface: described(job.ask.shape, job.surface, contents)?, ..job }, upper, Step::UpperDescribed),
        Step::UpperDescribed => describe(ctx, job, upper, Step::UpperAgain),
        Step::UpperAgain => {
            let job = Job { upper: described(job.ask.shape, job.upper, contents)?, ..job };
            lock(ctx, job, upper, NOSYSLOCK | READONLY, Step::UpperLocked)
        }
        Step::UpperLocked => {
            let job = Job { upper: locked(job.ask.shape, job.upper, succeeded, contents)?, ..job };
            plain(ctx, upper, ADD_REF, Step::UpperHeld, job)
        }
        Step::UpperHeld => describe(ctx, job, surface, Step::LowerAgain),
        Step::LowerAgain => lock(ctx, Job { surface: described(job.ask.shape, job.surface, contents)?, ..job }, surface, NOSYSLOCK, Step::LowerLocked),
        Step::LowerLocked => {
            let job = Job { surface: locked(job.ask.shape, job.surface, succeeded, contents)?, ..job };
            plain(ctx, surface, ADD_REF, Step::LowerHeld, job)
        }
        Step::LowerHeld => {
            let answer = match paint_upper(ctx, job)? {
                Ok(answer) => answer,
                Err(raised) => return Ok(raised),
            };
            if answer != 0 {
                return Err(unsupported(NAME, D3dx9Case::UnmeasuredFilter));
            }
            unlock(ctx, job, surface, Step::LowerUnlocked)
        }
        Step::LowerUnlocked => plain(ctx, surface, RELEASE, Step::LowerReleased, job),
        Step::LowerReleased => unlock(ctx, job, upper, Step::UpperUnlocked),
        Step::UpperUnlocked => plain(ctx, upper, RELEASE, Step::UpperReleased, job),
        Step::UpperReleased => plain(ctx, upper, RELEASE, Step::UpperDropped, job),
        Step::UpperDropped => {
            let level = job.level.saturating_add(1);
            let job = Job { upper: job.surface, level, ..job };
            if level >= job.levels {
                return plain(ctx, job.upper.object, RELEASE, Step::LastDropped, job);
            }
            surface_level(ctx, job, job.made.written(), level, Step::Lower)
        }
        Step::LastDropped => {
            let face = job.face.saturating_add(1);
            if job.ask.shape == Shape::Cube && face < FACES {
                return surface_level(ctx, Job { face, level: job.loaded, ..job }, job.made.written(), job.loaded, Step::Base);
            }
            complete(ctx, job)
        }
        Step::Updated => plain(ctx, job.made.staging, RELEASE, Step::StagingReleased, job),
        Step::StagingReleased => deliver(ctx, job),
        Step::Abandoned => Ok(Reply::Return(job.answer)),
    }
}
