//! 音量と釣り合いの Kani の証明。

use kome::Duration;

use super::{E_FAIL, E_INVALIDARG, E_NOTIMPL, Graph, VFW_E_MONO_AUDIO_HW};
use sake::host::SoundStream;
use crate::playback::Playback;

/// どの音量を頼んでも、範囲の値だけを覚えて答え、音楽を読み込む前は何も覚えない。
#[kani::proof]
#[kani::unwind(1)]
fn quartz_audio_answers() {
    let loaded: bool = kani::any();
    let (before, wanted): (i32, i32) = (kani::any(), kani::any());
    let song = if loaded { Some((SoundStream(4), Playback::new(Duration::from_nanos(kani::any())))) } else { None };
    let mut graph = Graph { song, volume: before, ..Graph::default() };
    let answer = graph.set_volume(wanted);
    if !loaded {
        assert_eq!((answer, graph.volume, graph.volume(), graph.balance()), (E_NOTIMPL, before, Err(E_NOTIMPL), E_NOTIMPL));
        return;
    }
    let fits = wanted <= 0 && wanted >= -10_000;
    assert_eq!(answer, if fits { E_FAIL } else { E_INVALIDARG });
    assert_eq!(graph.volume(), Ok(if fits { wanted } else { before }));
    assert_eq!(graph.balance(), VFW_E_MONO_AUDIO_HW);
}
