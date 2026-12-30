//! waveOutOpen の頼みを済ます殻。確かめの順は `sake_winmm_core::wave::open`。

use kome::{ProcessId, Resource};
use sake::end::End;
use sake::host::{Output, Sound, SoundStream};
use sake::run::Speakers;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Env, Reply, state};
use sake_save::Save;
use sake_winmm_core::wave::open::{Asked, Devices, Install, Told};

use crate::cases::WinmmCase;

use super::super::device::{Device, FormatError, Pcm, WaveFormat, sound};
use super::super::needs::{self, Service};
use super::super::{Wave, Winmm};
use super::{WAVERR_BADFORMAT, WOM_OPEN, announce, read_words};

const API: &str = "waveOutOpen";

/// waveOutOpen の借りる状態。
pub(super) const fn devices(ctx: &mut Ctx<'_, '_, Winmm>) -> Devices {
    Devices { sounds: matches!(ctx.core().speakers, Speakers::Virtual) }
}

/// WAVEFORMATEX を読んで確かめる。
///
/// # 契約
/// - 拒む: 読めない形式と 3 チャンネル以上は `Unsupported`
/// - 後: 形式か WAVERR_BADFORMAT @test(sake::guests waveinfo::the_default_host_matches_windows)
#[flux_rs::spec(fn(ProcessId, &mut Env, u32) -> Result<Result<Pcm, u32>, End>)]
fn format(process: ProcessId, env: &mut Env<'_>, addr: u32) -> Result<Result<Pcm, u32>, End> {
    let words = read_words::<4>(process, env, addr)?.ok_or(unsupported(API, WinmmCase::UnreadableWaveFormat))?;
    let [tag_channels, rate, avg, align_bits] = words;
    let [tag_low, tag_high, channels_low, channels_high] = tag_channels.to_le_bytes();
    let [align_low, align_high, bits_low, bits_high] = align_bits.to_le_bytes();
    let pcm = Pcm::new(WaveFormat {
        tag: u16::from_le_bytes([tag_low, tag_high]),
        channels: u16::from_le_bytes([channels_low, channels_high]),
        rate,
        avg,
        block: u16::from_le_bytes([align_low, align_high]),
        bits: u16::from_le_bytes([bits_low, bits_high]),
    });
    match pcm {
        Ok(pcm) => Ok(Ok(pcm)),
        Err(FormatError::Bad) => Ok(Err(WAVERR_BADFORMAT)),
        Err(FormatError::ManyChannels) => Err(unsupported(API, WinmmCase::ThreeOrMoreChannels)),
    }
}

/// 通知のスレッドと起こす印を作り、HWAVEOUT を書き、装置を登録してホストへ開いたと知らせ、最後のエラーを 0 にして WOM_OPEN を届ける。
///
/// # 契約
/// - 拒む: 書けない HWAVEOUT の出力先なら `End`。ハンドルや資源が尽きれば `Limit`
/// - 失敗: 変えうる ctx — 通知のスレッドと起こす印を作った後で HWAVEOUT を書けずに止まる
/// - 順序: HWAVEOUT を書いてから装置を登録し、その後で WOM_OPEN を届ける
fn install(ctx: &mut Ctx<'_, '_, Winmm>, Install { out, route, pcm, notify }: Install) -> Result<Reply, End> {
    let handle = ctx.dll_mut().take_handle().ok_or(End::Limit(Resource::Objects))?;
    let (service, wake) = needs::spawn_service(ctx, Service::Wave, handle)?;
    let (winmm, core, env) = ctx.parts();
    abi::write_bytes(core.process, env, out.at(), &out.encoded(handle)).or_unsupported(API, WinmmCase::UnwritableWaveOutOut)?;
    winmm.services.insert(service, handle);
    winmm.waves.insert(handle, Wave { device: Device::new(pcm), route, notify, width: out.width(), service, wake, calls: std::collections::VecDeque::new(), closed: false });
    env.outputs.push(Output::Sound(Sound::Open { stream: SoundStream(handle), format: sound(pcm) }));
    ctx.set_last_error(WinError::SUCCESS)?;
    announce(ctx, handle, WOM_OPEN)
}

impl Carry<Winmm> for Asked {
    fn carry<N: Save + Clone + core::fmt::Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Winmm>, keep: Keep<N>) -> Result<Carried<Told, N>, End> {
        match self {
            Asked::Window(hwnd) => Ok(Carried::Now(Told::Window(needs::window_exists(ctx, hwnd)), keep)),
            Asked::Format(addr) => {
                let (_, core, env) = ctx.parts();
                Ok(Carried::Now(Told::Format(format(core.process, env, addr.get())?), keep))
            }
            Asked::Install(order) => Ok(Carried::Later(install(ctx, order)?)),
        }
    }

    fn received(_: Arrived<'_>) -> Result<Told, End> {
        Err(state("waveOutOpen の頼みはその場で済む"))
    }
}
