use proptest::prelude::*;
use sake_shader::validate::Stage;

use super::{Unread, read_words};

/// 版の語・終わりの語・小さな命令・端の値が混ざる語。
fn word() -> impl Strategy<Value = u32> {
    prop_oneof![
        prop::sample::select(vec![0xFFFE_0101u32, 0xFFFF_0101, 0xFFFF_0200, 0xFFFF, 0x0000_0001, 0x0000_0042, 0x800F_0000, 0xA0E4_0000, 0xB0E4_0000]),
        any::<u32>(),
    ]
}

/// 語の列 `words` を順に返し、尽きたら失敗する読み手で読む。読んだ数も返す。
fn read(stage: Stage, words: &[u32]) -> (Result<Option<Vec<u32>>, Unread<()>>, usize) {
    let mut rest = words.iter();
    let answer = read_words(stage, || rest.next().copied().ok_or(()));
    (answer, words.len().saturating_sub(rest.len()))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// どんな語の列でも止まらず、受けた列は読んだ語そのもので終わりの語で終わる。
    #[test]
    fn accepted_words_are_the_words_read(stage in prop_oneof![Just(Stage::Vertex), Just(Stage::Pixel)], words in prop::collection::vec(word(), 0..24)) {
        let (answer, taken) = read(stage, &words);
        match answer {
            Ok(Some(kept)) => {
                prop_assert_eq!(words.get(..taken), Some(kept.as_slice()));
                prop_assert_eq!(kept.last(), Some(&0xFFFF));
                prop_assert_eq!(kept.first().and_then(|first| Stage::from_word(*first)), Some(stage));
            }
            Ok(None) | Err(Unread::Unmeasured) => prop_assert!(taken <= words.len()),
            Err(Unread::Source(())) => prop_assert_eq!(taken, words.len()),
        }
    }

    /// 版の語の段が違えば、その後を読まずに `None`。
    #[test]
    fn another_stage_is_refused_after_one_word(rest in prop::collection::vec(word(), 0..4)) {
        let mut words = vec![0xFFFE_0101];
        words.extend(rest);
        prop_assert_eq!(read(Stage::Pixel, &words), (Ok(None), 1));
    }
}

/// 色を写すだけの ps.1.1 は受けて、読んだ語を返す。
#[test]
fn a_minimal_pixel_shader_is_kept() {
    let words = [0xFFFF_0101, 0x0000_0001, 0x800F_0000, 0x90E4_0000, 0xFFFF];
    assert_eq!(read(Stage::Pixel, &words).0, Ok(Some(words.to_vec())));
}
