//! Blt の計画の性質。実機の答えとの一致は guest/ddmix・ddflags・ddpaint が見る。

use proptest::prelude::*;

use super::*;

/// 意味のある旗を高い確率で混ぜた dwFlags。
fn flags() -> impl Strategy<Value = u32> {
    const KNOWN: [u32; 10] = [
        DDBLT_COLORFILL, DDBLT_DDFX, DDBLT_DDROPS, DDBLT_KEYDEST, DDBLT_KEYDESTOVERRIDE,
        DDBLT_KEYSRC, DDBLT_KEYSRCOVERRIDE, DDBLT_ROP, DDBLT_ROTATIONANGLE, DDBLT_DEPTHFILL,
    ];
    (proptest::sample::subsequence(KNOWN.to_vec(), 0..4), prop_oneof![Just(0), any::<u32>()])
        .prop_map(|(known, other)| known.iter().fold(other & !KNOWN.iter().fold(0, |all, bit| all | bit), |all, bit| all | bit))
}

fn asked() -> impl Strategy<Value = Asked> {
    let operation = prop_oneof![Just(0x00CC_0020), Just(0x42), Just(0x00FF_0062), Just(0), any::<u32>()];
    let effects = prop_oneof![0..8u32, any::<u32>()];
    (flags(), effects, operation, any::<u32>(), any::<u32>())
        .prop_map(|(flags, effects, operation, fill, source_key)| Asked { flags, effects, operation, fill, source_key })
}

fn onto() -> impl Strategy<Value = Onto> {
    let format = prop_oneof![Just(Format::Rgb555), Just(Format::Rgb565), Just(Format::Rgb32), Just(Format::Argb32)];
    (any::<bool>(), format).prop_map(|(depth, format)| Onto { depth, format })
}

fn from() -> impl Strategy<Value = Option<SourceKey>> {
    proptest::option::of(proptest::option::of(any::<u32>()).prop_map(SourceKey))
}

proptest! {
    #[test]
    fn flags_without_effects_ignore_them(asked in asked(), others in asked(), onto in onto(), from in from()) {
        prop_assume!(!needs_fx(asked.flags));
        let changed = Asked { flags: asked.flags, ..others };
        prop_assert_eq!(plan(&asked, onto, from), plan(&changed, onto, from));
    }

    #[test]
    fn waiting_flags_change_nothing(asked in asked(), onto in onto(), from in from(), waits in any::<u32>()) {
        // DDBLT_ASYNC 0x200・DDBLT_WAIT 0x1000000・DDBLT_DONOTWAIT 0x8000000。
        let waiting = Asked { flags: asked.flags | (waits & 0x0900_0200), ..asked };
        prop_assert_eq!(plan(&asked, onto, from), plan(&waiting, onto, from));
    }

    #[test]
    fn copies_need_a_source_and_keep_one_key(asked in asked(), onto in onto(), from in from()) {
        if let Ok(Work::Copy { mirror, key }) = plan(&asked, onto, from) {
            let held = from.map(|SourceKey(key)| key);
            prop_assert!(held.is_some());
            if asked.flags & DDBLT_DDFX == 0 {
                prop_assert_eq!(mirror, Mirror::default());
            }
            let expected = if asked.flags & DDBLT_KEYSRCOVERRIDE != 0 {
                Some(asked.source_key)
            } else if asked.flags & DDBLT_KEYSRC != 0 {
                held.flatten()
            } else {
                None
            };
            prop_assert_eq!(key, expected);
        }
    }

    #[test]
    fn a_destination_key_is_never_taken(asked in asked(), onto in onto(), from in from()) {
        prop_assume!(asked.flags & (DDBLT_KEYDEST | DDBLT_KEYDESTOVERRIDE) != 0);
        prop_assert!(plan(&asked, onto, from).is_err());
    }
}

proptest! {
    #[test]
    fn the_unused_byte_is_cleared(raw: u32) {
        let made = without_unused_byte(raw);
        prop_assert_eq!(made, raw % 0x0100_0000);
    }
}
