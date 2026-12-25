//! ADPCM のブロックの復号の性質。値は guest/xaudioadpcm.golden と guest/xaudioadpcmt.golden と比べる (tests/xaudio2.rs)。

use proptest::collection::vec;
use proptest::prelude::*;

use super::{Block, Unmeasured};
use crate::units::Channels;

proptest! {
    /// 係数の番号が表にあるブロックの列は、ブロックごとに [`Block::frames`] 標本になり、無いものは番号を答える。
    #[test]
    fn blocks_decode_to_their_frames(channels in 1..3u32, size in prop_oneof![Just(32u32), Just(64), Just(128), Just(256), Just(512)], mut bytes in vec(any::<u8>(), 0..2048), predictor: u8) {
        let channels = Channels::new(channels).unwrap();
        let block = Block::new(size).unwrap();
        let align = usize::try_from(block.bytes(channels)).unwrap();
        for chunk in bytes.chunks_mut(align) {
            for byte in chunk.iter_mut().take(usize::from(channels.count())) {
                *byte = predictor;
            }
        }
        let blocks = bytes.chunks_exact(align).count();
        match block.decode(channels, &bytes) {
            Ok(decoded) => {
                prop_assert!(predictor < 23 || blocks == 0);
                let samples = usize::try_from(block.frames()).unwrap().checked_mul(usize::from(channels.count())).unwrap();
                prop_assert_eq!(decoded.len(), blocks.checked_mul(samples).and_then(|samples| samples.checked_mul(2)).unwrap());
            }
            Err(Unmeasured(found)) => prop_assert!(found == predictor && predictor >= 23),
        }
    }
}
