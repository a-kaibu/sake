//! 出力装置の列は [`sake_winmm_core::wave::queue`]。ここはホストへ渡す形式への読み替え。

use sake::host::{SoundFormat, SoundSample};
pub use sake_winmm_core::wave::pcm::{FormatError, Pcm, Sample, WaveFormat};
pub use sake_winmm_core::wave::queue::{Buffer, Clock, Device, Looping, Progress, Settled};

/// ホストへ渡す形式。
///
/// # 契約
/// - 後: 周波数・チャンネル数と、ビット数の表し方 @test(sake::gui gui::the_gui_scenario_matches_windows)
#[must_use]
pub const fn sound(pcm: Pcm) -> SoundFormat {
    let sample = match pcm.sample() {
        Sample::Unsigned8 => SoundSample::Unsigned8,
        Sample::Signed16 => SoundSample::Signed16,
        Sample::Float32 => SoundSample::Float32,
    };
    SoundFormat { rate: pcm.rate(), channels: pcm.channels(), sample }
}
