//! 装置に尋ねて、戻りを受ける。

use sake_winapi::invoke::{Argument, Returned};
use sake_winapi::step::Halt;

use super::require::begin;
use crate::texture::Kind;
use super::types::{Goal, Job, Request, Step, Unit};
use super::{CAPS_BYTES, CHECK_DEVICE_FORMAT, CREATE_CUBE_TEXTURE, CREATE_TEXTURE, CREATE_VOLUME_TEXTURE, DEVICE9EX, GET_DEVICE_CAPS, GET_DIRECT3D, GET_DISPLAY_MODE, INVALIDCALL, MANAGED, MODE_BYTES, NOTAVAILABLE, QUERY_INTERFACE, RELEASE};
use crate::calls::texfile::{self, Made, Texturing};
use crate::calls::texfile::Next;
use crate::calls::{Math, broken, call, done};
use crate::texture::{self as rules, Extent, FORMATS, Fit, Limits, Supported};

/// `object` の表の `slot` 番目の方法を呼び、戻ったら `job` を続ける。
///
/// # 契約
/// - 拒む: [`call`] と同じ
/// - 後: [`call`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn invoke(state: &mut Math<'_>, object: u32, slot: u32, rest: Vec<Argument>, job: Job) -> Next {
    call(state, (object, slot), rest, Texturing::Require(job))
}

/// 装置の QueryInterface(IDirect3DDevice9Ex) を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn query_extended(state: &mut Math<'_>, job: Job) -> Next {
    invoke(state, job.device, QUERY_INTERFACE, vec![Argument::Block(DEVICE9EX.to_vec()), Argument::Block(vec![0; 4])], job)
}

/// 装置の GetDirect3D を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn ask_direct3d(state: &mut Math<'_>, job: Job) -> Next {
    invoke(state, job.device, GET_DIRECT3D, vec![Argument::Block(vec![0; 4])], Job { step: Step::Direct3d, ..job })
}

/// 装置の GetDeviceCaps を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn ask_caps(state: &mut Math<'_>, job: Job) -> Next {
    invoke(state, job.device, GET_DEVICE_CAPS, vec![Argument::Block(vec![0; CAPS_BYTES])], job)
}

/// `unit` の IDirect3D9 の CheckDeviceFormat を `number` 番目の形式について呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ。番号が表の外なら `End`
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn ask_format(state: &mut Math<'_>, job: Job, unit: Unit, number: u32, supported: u64) -> Next {
    let format = usize::try_from(number).ok().and_then(|at| FORMATS.get(at)).copied().ok_or(broken("聞く形式の番号"))?;
    let args = [unit.adapter, unit.kind, unit.display, job.request.usage, job.shape.resource(), format].map(Argument::Value).to_vec();
    invoke(state, unit.direct3d, CHECK_DEVICE_FORMAT, args, Job { step: Step::Format { unit, number, supported }, ..job })
}

/// 規則に渡す、頼まれた大きさと段。
pub(super) const fn asked(request: Request) -> Extent {
    Extent { width: request.width, height: request.height, depth: request.depth, mips: request.mips }
}

/// 渡した中身の最後の `at` 語目。
pub(super) fn word(contents: &[Vec<u8>], at: usize) -> Result<u32, Halt> {
    contents.last().and_then(|block| block.as_chunks::<4>().0.get(at)).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(broken("装置に渡した中身が戻っていない"))
}

/// `job` の待っていた方法が `result` で戻った続き。
///
/// # 契約
/// - 拒む: 渡した中身が戻っていないか、方法の番地を読めなければ `End`
/// - 後: 次の方法の呼び出しか、頼みの答え @test(sake::guests d3dxtexture::the_default_host_matches_windows)
pub(in crate::calls) fn returned(state: &mut Math<'_>, job: Job, reply: &Returned) -> Next {
    let (result, contents) = (reply.value, reply.blocks.as_slice());
    let succeeded = result.cast_signed() >= 0;
    match job.step {
        Step::Extended | Step::ExtendedFirst | Step::ExtendedAgain { .. } if succeeded => {
            let found = word(contents, 0)?;
            invoke(state, found, RELEASE, Vec::new(), Job { step: Step::ReleaseExtended, ..job })
        }
        Step::Extended => ask_direct3d(state, job),
        Step::ExtendedFirst => begin(state, job),
        Step::ReleaseExtended => done(INVALIDCALL),
        Step::Direct3d => {
            let direct3d = if succeeded { word(contents, 0)? } else { 0 };
            ask_caps(state, Job { step: Step::Caps { direct3d }, ..job })
        }
        Step::Caps { direct3d } => {
            let unit = Unit { direct3d, adapter: word(contents, 1)?, kind: word(contents, 0)?, display: 0 };
            let args = vec![Argument::Value(0), Argument::Block(vec![0; MODE_BYTES])];
            invoke(state, job.device, GET_DISPLAY_MODE, args, Job { step: Step::Mode { unit }, ..job })
        }
        Step::Mode { unit } => {
            if unit.direct3d == 0 {
                return ask_caps(state, Job { step: Step::Limits { format: job.request.format }, ..job });
            }
            ask_format(state, job, Unit { display: word(contents, 3)?, ..unit }, 0, 0)
        }
        Step::Format { unit, number, supported } => {
            let supported = if succeeded { Supported(supported).with(number) } else { Supported(supported) };
            match rules::next_question(rules::Question { requested: job.request.format, number }, succeeded) {
                Some(next) => ask_format(state, job, unit, next, supported.0),
                None => invoke(state, unit.direct3d, RELEASE, Vec::new(), Job { step: Step::ReleaseDirect3d { supported: supported.0 }, ..job }),
            }
        }
        Step::ReleaseDirect3d { supported } => match rules::choose(job.request.format, Supported(supported)) {
            Some(format) => ask_caps(state, Job { step: Step::Limits { format }, ..job }),
            None => done(NOTAVAILABLE),
        },
        Step::Limits { format } => {
            let limits = Limits { texture: word(contents, 15)?, max_width: word(contents, 22)?, max_height: word(contents, 23)?, max_volume: word(contents, 24)?, max_aspect: word(contents, 26)? };
            let size = rules::adjusted(job.shape, asked(job.request), rules::Traits { usage: job.request.usage, format }, Fit::Device(limits));
            finish(job, size, format)
        }
        Step::ExtendedAgain { width, height, mips, format } => create(state, job, Extent { width, height, depth: 1, mips }, format),
        Step::Created => done(result),
        Step::Noted { width, height, depth, mips, format } => noted(state, job, Extent { width, height, depth, mips }, format),
        Step::CreatedForFile { width, height, mips, format, depth } => {
            let Goal::File { ask } = job.goal else {
                return Err(broken("ファイルでない頼みの CreateTexture"));
            };
            if !succeeded {
                return done(result);
            }
            texfile::created(state, ask, Made { target: word(contents, 0)?, staging: 0, width, height, mips, format, depth })
        }
    }
}

/// 直した大きさ `size` と形式 `format` で頼みに答える。
///
/// d3dx は能力から値を直すと、ERROR_MOD_NOT_FOUND を最後のエラーに残す (guest/d3dxtexpath.golden)。
///
/// # 契約
/// - 後: 最後のエラーを置くことを頼んでから [`noted`] @test(tests::a_scratch_texture_is_answered_without_the_device)
pub(super) fn finish(job: Job, size: Extent, format: u32) -> Next {
    let step = Step::Noted { width: size.width, height: size.height, depth: size.depth, mips: size.mips, format };
    Ok(crate::calls::texfile::Made::noting(Texturing::Require(Job { step, ..job })))
}

/// 調べる頼みは値を書く。作る頼みは作る方法を呼ぶ。
///
/// # 契約
/// - 拒む: 書けない番地は access violation
/// - 後: 調べる頼みは値を書いて S_OK。作る頼みは CreateTexture を呼ぶ (MANAGED は先に Ex の装置かをもう一度聞く) @test(tests::a_scratch_texture_is_answered_without_the_device)
fn noted(state: &mut Math<'_>, job: Job, size: Extent, format: u32) -> Next {
    match job.goal {
        Goal::Check { width, height, mips, format: to, depth } => {
            for (at, value) in [(width, size.width), (height, size.height), (depth, size.depth), (mips, size.mips), (to, format)] {
                if at.get() != 0 {
                    state.guest.write_words(at, &[value])?;
                }
            }
            done(0)
        }
        Goal::Create { .. } if job.request.pool == MANAGED && job.shape == Kind::Flat => {
            query_extended(state, Job { step: Step::ExtendedAgain { width: size.width, height: size.height, mips: size.mips, format }, ..job })
        }
        Goal::Create { .. } | Goal::File { .. } => create(state, job, size, format),
    }
}

/// 装置の形ごとの作る方法を呼ぶ。
///
/// # 契約
/// - 拒む: [`invoke`] と同じ。調べる頼みなら `End`
/// - 後: [`invoke`] と同じ @test(sake::guests d3dxtexture::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りる
pub(super) fn create(state: &mut Math<'_>, job: Job, size: Extent, format: u32) -> Next {
    let (out, step) = match job.goal {
        Goal::Create { texture } => (Argument::Value(texture.get()), Step::Created),
        Goal::File { .. } => (Argument::Block(vec![0; 4]), Step::CreatedForFile { width: size.width, height: size.height, mips: size.mips, format, depth: size.depth }),
        Goal::Check { .. } => return Err(broken("作らない頼みの CreateTexture")),
    };
    let request = job.request;
    let (slot, sizes) = match job.shape {
        Kind::Flat => (CREATE_TEXTURE, vec![size.width, size.height]),
        Kind::Cube => (CREATE_CUBE_TEXTURE, vec![size.width]),
        Kind::Volume => (CREATE_VOLUME_TEXTURE, vec![size.width, size.height, size.depth]),
    };
    let rest = [size.mips, request.usage, format, request.pool].map(Argument::Value);
    let args = sizes.into_iter().map(Argument::Value).chain(rest).chain([out, Argument::Value(0)]).collect();
    invoke(state, job.device, slot, args, Job { step, ..job })
}
