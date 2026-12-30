//! 呼んだ方法の戻りを受けて、次の段へ進む。

use sake_geom::Size;
use sake_winapi::invoke::{Argument, Returned};

use super::begin::{begin, picture};
use super::faces::{describe, described, invoke, lock, locked, plain, surface_level, unlock, word};
use super::paint::{paint_picture, paint_upper};
use super::types::{Ask, Job, Made, Step, Surface};
use super::{ADD_REF, FACES, GET_LEVEL_COUNT, GET_TYPE, NOSYSLOCK, Next, POOL_DEFAULT, READONLY, RELEASE, UPDATE_TEXTURE};
use crate::bitmap::{MipFilter, Place};
use crate::calls::texture::Shape;
use crate::calls::{Math, done, refused};
use crate::cases::D3dx9Case;
use crate::image::FileFormat;

/// 画像から段を書いた後。次の段か次の面を画像から書くか、一つ上の段から作るか、仕上げる。
pub(super) fn after_picture(state: &mut Math<'_>, job: Job) -> Next {
    // 段の数はテクスチャに聞かず、作ったときの大きさから数える。
    let count = crate::load::level_count(job.made.mips, Size { width: job.made.width, height: job.made.height });
    let level = job.level.saturating_add(1);
    if level < count {
        let Ok((found, _)) = picture(state, &job.ask, Place { face: job.face, level: job.level })? else { return Err(refused(D3dx9Case::UnreadableImage)) };
        let unfiltered = MipFilter::read(found, job.ask.mip_filter).filter == 0;
        if found.mips <= 1 && unfiltered && found.file == FileFormat::Dds {
            return Err(refused(D3dx9Case::UnmeasuredFilter));
        }
        if found.mips > 1 || unfiltered {
            return surface_level(state, Job { level, ..job }, job.made.written(), level, Step::Surface);
        }
    }
    // 立方体は、六つの面を画像から書き終えてから下の段を作る。
    let face = job.face.saturating_add(1);
    if job.ask.shape == Shape::Cube && face < FACES {
        return surface_level(state, Job { face, level: 0, ..job }, job.made.written(), 0, Step::Surface);
    }
    if level >= count {
        return complete(state, job);
    }
    plain(state, job.made.written(), GET_TYPE, Step::Kind, Job { face: 0, loaded: job.level, ..job })
}

/// 画素を書き終えた後。写しがあれば送り、ポインタを書いて答える。
pub(super) fn complete(state: &mut Math<'_>, job: Job) -> Next {
    if job.made.staging != 0 {
        let args = vec![Argument::Value(job.made.staging), Argument::Value(job.made.target)];
        return invoke(state, job.ask.device, UPDATE_TEXTURE, args, Job { step: Step::Updated, ..job });
    }
    deliver(state, job)
}

/// ポインタを書いて答える。
pub(super) fn deliver(state: &mut Math<'_>, job: Job) -> Next {
    state.guest.write_words(job.ask.out, &[job.made.target])?;
    done(0)
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
pub(super) fn returned(state: &mut Math<'_>, job: Job, reply: &Returned) -> Next {
    let (result, contents) = (reply.value, reply.blocks.as_slice());
    let succeeded = result.cast_signed() >= 0;
    let surface = job.surface.object;
    let upper = job.upper.object;
    match job.step {
        Step::Pool if succeeded => {
            let found = word(contents, 1, 0)?;
            plain(state, found, RELEASE, Step::PoolReleased, job)
        }
        Step::Pool => begin(state, job.ask),
        Step::PoolReleased => begin(state, Ask { pool: POOL_DEFAULT, ..job.ask }),
        Step::Staged => {
            if !succeeded {
                return Err(refused(D3dx9Case::UnmeasuredStaging));
            }
            let made = Made { staging: word(contents, 0, 0)?, ..job.made };
            surface_level(state, Job { made, ..job }, made.written(), 0, Step::Surface)
        }
        Step::Surface => {
            let object = word(contents, 0, 0)?;
            describe(state, Job { surface: Surface { object, ..Surface::default() }, ..job }, object, Step::Described)
        }
        Step::Described => {
            let job = Job { surface: described(job.ask.shape, job.surface, contents)?, ..job };
            lock(state, job, surface, NOSYSLOCK, Step::Locked)
        }
        Step::Locked => {
            let job = Job { surface: locked(job.ask.shape, job.surface, succeeded, contents)?, ..job };
            plain(state, surface, ADD_REF, Step::Held, job)
        }
        Step::Held => {
            let answer = paint_picture(state, &job)?;
            unlock(state, Job { answer, ..job }, surface, Step::Unlocked)
        }
        Step::Unlocked => plain(state, surface, RELEASE, Step::Released, job),
        Step::Released => plain(state, surface, RELEASE, Step::Dropped, job),
        Step::Dropped if job.answer != 0 => plain(state, job.made.target, RELEASE, Step::Abandoned, job),
        Step::Dropped => after_picture(state, job),
        Step::Kind => plain(state, job.made.written(), GET_LEVEL_COUNT, Step::Count, job),
        Step::Count => surface_level(state, Job { levels: result, ..job }, job.made.written(), job.level, Step::Base),
        Step::Base => {
            let upper = Surface { object: word(contents, 0, 0)?, ..Surface::default() };
            let level = job.level.saturating_add(1);
            surface_level(state, Job { upper, level, ..job }, job.made.written(), level, Step::Lower)
        }
        Step::Lower => {
            let object = word(contents, 0, 0)?;
            let job = Job { surface: Surface { object, ..Surface::default() }, ..job };
            // 立体の段は GetDesc を、上の段、下の段の順に一度ずつ呼ぶ (guest/d3dxtexcube.golden)。
            if job.ask.shape == Shape::Volume {
                return describe(state, job, upper, Step::UpperAgain);
            }
            describe(state, job, object, Step::LowerDescribed)
        }
        Step::LowerDescribed => describe(state, Job { surface: described(job.ask.shape, job.surface, contents)?, ..job }, upper, Step::UpperDescribed),
        Step::UpperDescribed => describe(state, job, upper, Step::UpperAgain),
        Step::UpperAgain => {
            let job = Job { upper: described(job.ask.shape, job.upper, contents)?, ..job };
            lock(state, job, upper, NOSYSLOCK | READONLY, Step::UpperLocked)
        }
        Step::UpperLocked => {
            let job = Job { upper: locked(job.ask.shape, job.upper, succeeded, contents)?, ..job };
            plain(state, upper, ADD_REF, Step::UpperHeld, job)
        }
        Step::UpperHeld => describe(state, job, surface, Step::LowerAgain),
        Step::LowerAgain => lock(state, Job { surface: described(job.ask.shape, job.surface, contents)?, ..job }, surface, NOSYSLOCK, Step::LowerLocked),
        Step::LowerLocked => {
            let job = Job { surface: locked(job.ask.shape, job.surface, succeeded, contents)?, ..job };
            plain(state, surface, ADD_REF, Step::LowerHeld, job)
        }
        Step::LowerHeld => {
            let answer = paint_upper(state, &job)?;
            if answer != 0 {
                return Err(refused(D3dx9Case::UnmeasuredFilter));
            }
            unlock(state, job, surface, Step::LowerUnlocked)
        }
        Step::LowerUnlocked => plain(state, surface, RELEASE, Step::LowerReleased, job),
        Step::LowerReleased => unlock(state, job, upper, Step::UpperUnlocked),
        Step::UpperUnlocked => plain(state, upper, RELEASE, Step::UpperReleased, job),
        Step::UpperReleased => plain(state, upper, RELEASE, Step::UpperDropped, job),
        Step::UpperDropped => {
            let level = job.level.saturating_add(1);
            let job = Job { upper: job.surface, level, ..job };
            if level >= job.levels {
                return plain(state, job.upper.object, RELEASE, Step::LastDropped, job);
            }
            let written = job.made.written();
            surface_level(state, job, written, level, Step::Lower)
        }
        Step::LastDropped => {
            let face = job.face.saturating_add(1);
            if job.ask.shape == Shape::Cube && face < FACES {
                return surface_level(state, Job { face, level: job.loaded, ..job }, job.made.written(), job.loaded, Step::Base);
            }
            complete(state, job)
        }
        Step::Updated => plain(state, job.made.staging, RELEASE, Step::StagingReleased, job),
        Step::StagingReleased => deliver(state, job),
        Step::Abandoned => done(job.answer),
    }
}
