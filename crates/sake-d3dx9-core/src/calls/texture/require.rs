//! 確かめる関数と作る関数の入口。

use sake_winapi::args::{ComObject, D3dFormat, Extent as Side, Flags, ValueType};
use sake_winapi::guest::Va;
use sake_winapi::invoke::Returned;
use sake_winapi::step::Operation;

use super::answers::{ask_direct3d, asked, finish, query_extended};
use crate::texture::Kind;
use super::types::{Goal, Job, Request, Step};
use super::{INVALIDCALL, MANAGED};
use crate::calls::texfile::{Ask, Next, Texturing, resumed};
use crate::calls::{Math, Need, done};
use crate::texture::{self as rules, Extent, Fit};

macro_rules! operation {
    ($(#[$doc:meta])* $name:ident, $args:ty, |$state:ident, $given:pat_param| $start:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Math<'a>;
            type Ask = Need;
            type Next = Texturing;

            /// # 契約
            /// - 拒む: 読めない・書けない番地は access violation
            /// - 後: 装置が NULL か、テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は装置に聞く @test(tests::a_missing_device_is_refused)
            fn start(mut $state: Math<'_>, $given: $args) -> Next {
                let $state = &mut $state;
                $start
            }

            /// # 契約
            /// - 後: 次の頼みか答え @test(tests::a_scratch_texture_is_answered_without_the_device)
            fn resume(state: Math<'_>, next: Texturing, reply: Returned) -> Next {
                resumed(state, next, reply)
            }
        }
    };
}

operation!(
    /// D3DXCheckTextureRequirements。
    CheckTextureRequirements,
    (ComObject, Va, Va, Va, Flags, Va, ValueType),
    |state, (device, width, height, mips, usage, format, pool)| check(state, (device, Kind::Flat), [width, height, Va::new(0), mips, format], (usage.0, pool.0))
);

operation!(
    /// D3DXCheckCubeTextureRequirements。
    CheckCubeTextureRequirements,
    (ComObject, Va, Va, Flags, Va, ValueType),
    |state, (device, size, mips, usage, format, pool)| check(state, (device, Kind::Cube), [size, Va::new(0), Va::new(0), mips, format], (usage.0, pool.0))
);

operation!(
    /// D3DXCheckVolumeTextureRequirements。
    CheckVolumeTextureRequirements,
    (ComObject, Va, Va, Va, Va, Flags, Va, ValueType),
    |state, (device, width, height, depth, mips, usage, format, pool)| check(state, (device, Kind::Volume), [width, height, depth, mips, format], (usage.0, pool.0))
);

operation!(
    /// D3DXCreateTexture。
    CreateTexture,
    (ComObject, Side, Side, Side, Flags, D3dFormat, ValueType, Va),
    |state, (device, width, height, mips, usage, format, pool, texture)| {
        let request = Request { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: 1 };
        make(state, (device, Kind::Flat), request, texture)
    }
);

operation!(
    /// D3DXCreateCubeTexture。
    CreateCubeTexture,
    (ComObject, Side, Side, Flags, D3dFormat, ValueType, Va),
    |state, (device, size, mips, usage, format, pool, texture)| {
        let request = Request { width: size.0.cast_unsigned(), height: rules::DEFAULT, mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: 1 };
        make(state, (device, Kind::Cube), request, texture)
    }
);

operation!(
    /// D3DXCreateVolumeTexture。
    CreateVolumeTexture,
    (ComObject, Side, Side, Side, Side, Flags, D3dFormat, ValueType, Va),
    |state, (device, width, height, depth, mips, usage, format, pool, texture)| {
        let request = Request { width: width.0.cast_unsigned(), height: height.0.cast_unsigned(), mips: mips.0.cast_unsigned(), usage: usage.0, format: format.0, pool: pool.0, depth: depth.0.cast_unsigned() };
        make(state, (device, Kind::Volume), request, texture)
    }
);

/// 要件を調べる。`places` は幅・高さ・奥行き・段・形式の値の番地 (NULL は指定なし)。
///
/// # 契約
/// - 拒む: 読めない・書けない番地は access violation
/// - 後: 装置が NULL か、テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は装置に聞いて直した値を書く @test(sake::guests d3dxtexture::the_default_host_matches_windows) @test(sake::guests d3dxcube::the_default_host_matches_windows)
pub(super) fn check(state: &mut Math<'_>, (device, shape): (ComObject, Kind), places: [Va; 5], (usage, pool): (u32, u32)) -> Next {
    if device.0 == 0 || rules::refused(rules::Storage { usage, pool }) {
        return done(INVALIDCALL);
    }
    let mut given = [rules::DEFAULT, rules::DEFAULT, rules::DEFAULT, 0, 0];
    for (value, from) in given.iter_mut().zip(places) {
        if from.get() != 0 {
            [*value] = state.guest.words(from)?;
        }
    }
    let [asked_width, asked_height, asked_depth, asked_mips, asked_format] = given;
    let request = Request { width: asked_width, height: asked_height, mips: asked_mips, usage, format: asked_format, pool, depth: asked_depth };
    let [width, height, depth, mips, format] = places;
    begin(state, Job { goal: Goal::Check { width, height, mips, format, depth }, device: device.0, request, step: Step::Extended, shape })
}

/// ファイルからのテクスチャを作る。[`make`] と同じ流れで、できた後は [`file::created`] が画素を書く。
///
/// # 契約
/// - 拒む: [`make`] と同じ
/// - 後: テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は直した値で CreateTexture を呼ぶ @test(sake::guests d3dxtexfile::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(in crate::calls) fn make_for_file(state: &mut Math<'_>, ask: Ask, asked: Extent, format: u32) -> Next {
    let request = Request { width: asked.width, height: asked.height, mips: asked.mips, usage: ask.usage(), format, pool: ask.pool(), depth: asked.depth };
    if rules::refused(rules::Storage { usage: request.usage, pool: request.pool }) {
        return done(INVALIDCALL);
    }
    // ファイルからは、MANAGED の問い合わせを二度とも装置に聞き始める前にする (キューブと立体と同じ)。
    let (device, shape) = (ask.device(), ask.shape());
    let job = Job { goal: Goal::File { ask }, device, request, step: Step::Extended, shape };
    if request.pool == MANAGED {
        return query_extended(state, Job { step: Step::ExtendedFirst, ..job });
    }
    begin(state, job)
}

/// テクスチャを作る。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: 装置か出力先が NULL、テクスチャに使えない使い方と置き場は D3DERR_INVALIDCALL。他は直した値で装置の作る方法を呼び、その答え @test(sake::guests d3dxtexture::the_default_host_matches_windows) @test(sake::guests d3dxcube::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn make(state: &mut Math<'_>, (device, shape): (ComObject, Kind), request: Request, texture: Va) -> Next {
    if device.0 == 0 || texture.get() == 0 || rules::refused(rules::Storage { usage: request.usage, pool: request.pool }) {
        return done(INVALIDCALL);
    }
    let job = Job { goal: Goal::Create { texture }, device: device.0, request, step: Step::Extended, shape };
    if request.pool == MANAGED && shape != Kind::Flat {
        return query_extended(state, Job { step: Step::ExtendedFirst, ..job });
    }
    begin(state, job)
}

/// 装置に聞き始める。置き場が scratch なら何も聞かずに直す。
///
/// # 契約
/// - 拒む: 方法の番地を読めなければ access violation
/// - 後: MANAGED は Ex の装置かを聞き、SCRATCH は [`finish`]、他は GetDirect3D を呼ぶ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn begin(state: &mut Math<'_>, job: Job) -> Next {
    let request = job.request;
    match request.pool {
        rules::SCRATCH => {
            let format = rules::scratch_format(request.format);
            let size = rules::adjusted(job.shape, asked(request), rules::Traits { usage: request.usage, format }, Fit::Scratch);
            finish(job, size, format)
        }
        MANAGED => query_extended(state, Job { step: Step::Extended, ..job }),
        _ => ask_direct3d(state, job),
    }
}
