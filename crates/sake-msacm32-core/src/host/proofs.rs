//! 管理の値の計算の Kani の証明。

use std::num::NonZeroU32;

use super::{Listener, Object, STEP, gsm_fields, law_fields};
use crate::pcm::{Bits, Channels, Pcm};

/// どの種類のハンドルも、付けた順の番号に戻る。違う種類のハンドルは同じ値にならず、並びに無い値は番号を持たない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_handle_ordinals() {
    let any = || match kani::any() {
        0u8 => Object::Driver,
        1 => Object::Open,
        2 => Object::Stream,
        _ => Object::Module,
    };
    let (kind, other, at, handle): (Object, Object, u32, u32) = (any(), any(), kani::any(), kani::any());
    if let Some(made) = kind.handle(at) {
        assert_eq!(kind.ordinal(made), Some(at));
        assert!(made != 0 && (other == kind || other.ordinal(made).is_none()));
    }
    let first = kind.first();
    assert_eq!(kind.ordinal(handle).is_some(), handle >= first && (handle - first) % STEP == 0);
}

/// ウィンドウと関数の受け手は NULL を渡せず、同期の流れには受け手の番地も値も渡せない。
#[kani::proof]
#[kani::unwind(1)]
fn acm_stream_listeners() {
    let (callback, instance): (u64, u64) = (kani::any(), kani::any());
    let flags: u32 = kani::any();
    let kind = flags >> 16 & 7;
    let refused = (callback == 0 && (kind == 1 || kind == 3)) || (flags & 2 == 0 && (callback | instance) != 0);
    assert_eq!(Listener { callback, instance, flags }.listens(), !refused);
}

/// どれかの 1・2 チャンネルと 8・16 ビットの PCM。
fn any_pcm() -> Option<Pcm> {
    let channels = if kani::any() { Channels::Mono } else { Channels::Stereo };
    let bits = if kani::any() { Bits::Eight } else { Bits::Sixteen };
    NonZeroU32::new(kani::any()).map(|rate| Pcm { channels, rate, bits })
}

/// G.711 は一つの標本が一バイト。GSM 6.10 は一つのチャンネルだけで、平均のバイト数は一秒のブロックの大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn acm_law_shapes() {
    let Some(pcm) = any_pcm() else { return };
    let (rate, tag) = (pcm.rate.get(), kani::any());
    let law = law_fields(tag, pcm);
    assert_eq!((law.tag, law.channels, law.rate, law.align, law.bits), (tag, pcm.channels.number(), rate, pcm.channels.number(), 8));
    assert_eq!(law.average, rate.wrapping_mul(u32::from(law.align)));
    let gsm = gsm_fields(pcm);
    assert_eq!(gsm.is_some(), pcm.channels == Channels::Mono);
    if let Some(gsm) = gsm {
        assert_eq!((gsm.tag, gsm.channels, gsm.rate, gsm.align, gsm.bits), (0x31, 1, rate, 65, 0));
        assert_eq!(u64::from(gsm.average), u64::from(rate) * 65 / 320);
    }
}
