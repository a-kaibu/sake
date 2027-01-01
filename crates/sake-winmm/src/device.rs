//! 出力装置の列は [`sake_winmm_core::wave::queue`]。ここはホストへ渡す形式への読み替え。

pub use sake_winmm_core::wave::pcm::{FormatError, Pcm, Sample, WaveFormat};
pub use sake_winmm_core::wave::queue::{Buffer, Clock, Device, Looping, Progress, Settled};

pub use sake_winmm_core::wave::transport::sound;
