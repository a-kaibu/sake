use proptest::prelude::*;

use super::Songs;

proptest! {
    /// 入れた中身は、どれも違う番号の流れで覚える。
    #[test]
    fn each_song_has_its_own_stream(files in prop::collection::vec(prop::collection::vec(any::<u8>(), 0..4), 0..6)) {
        let mut songs = Songs::default();
        let streams: Vec<_> = files.iter().map(|file| songs.insert(file).unwrap()).collect();
        for (stream, file) in streams.iter().zip(&files) {
            prop_assert_eq!(songs.files.get(stream), Some(file));
        }
        prop_assert_eq!(songs.files.len(), files.len());
    }
}
