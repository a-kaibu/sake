//! mmio のファイルの状態と写す数の性質。

use proptest::prelude::*;

use super::{ALLOCATED, DIRTY, Distance, Ending, File, Growth, Held, INFO_WORDS, Transfer};

fn a_file(words: [u32; 8]) -> File {
    let mut file = File::from_words([0; INFO_WORDS]);
    let [flags, size, buffer, next, end_read, end_write, buffer_at, disk_at] = words;
    (file.flags, file.size, file.buffer, file.next) = (flags, size, buffer, next);
    (file.end_read, file.end_write, file.buffer_at, file.disk_at) = (end_read, end_write, buffer_at, disk_at);
    file
}

proptest! {
    #[test]
    fn a_relocated_buffer_keeps_its_offset(words: [u32; 8], buffer: u32, size: u32) {
        let before = a_file(words);
        let mut file = before;
        file.relocate(Held { buffer, size });
        prop_assert_eq!(file.next.wrapping_sub(file.buffer), before.next.wrapping_sub(before.buffer));
        prop_assert_eq!((file.buffer, file.size, file.end_read), (buffer, size, file.end_write));
    }

    #[test]
    fn a_growth_adds_the_larger_step(words: [u32; 8], step: u32, short: u32) {
        let file = a_file(words);
        let wanted = u64::from(file.size).saturating_add(u64::from(step.max(short)));
        prop_assert_eq!(file.grown_size(Growth { step, short }).map(u64::from), (wanted <= 0x7FFF_FFFF && wanted > 0).then_some(wanted));
    }

    #[test]
    fn a_cursor_moves_by_what_it_read(words: [u32; 8], part: u32) {
        let before = a_file(words);
        let mut file = before;
        prop_assert_eq!(u64::from(file.readable()), u64::from(file.end_read).saturating_sub(u64::from(file.next)));
        file.read_past(part);
        prop_assert_eq!(file.next, before.next.wrapping_add(part));
        prop_assert_eq!(file.flags, before.flags);
    }

    #[test]
    fn a_cursor_moves_by_what_it_wrote(words: [u32; 8], part: u32) {
        let before = a_file(words);
        let mut file = before;
        prop_assert_eq!(u64::from(file.writable()), u64::from(file.end_write).saturating_sub(u64::from(file.next)));
        file.wrote(part);
        prop_assert_eq!(file.next, before.next.wrapping_add(part));
        prop_assert_eq!(file.flags, before.flags | DIRTY);
        prop_assert_eq!(file.end_read, before.end_read.max(file.next));
    }

    #[test]
    fn the_end_of_a_buffer_is_past_its_content(words: [u32; 8]) {
        let file = a_file(words);
        prop_assert_eq!(file.content_end().wrapping_sub(file.buffer_at), file.end_read.wrapping_sub(file.buffer));
    }

    #[test]
    fn dropping_a_mark_keeps_the_rest(words: [u32; 8]) {
        let mut file = a_file(words);
        let flags = file.flags;
        file.written_back();
        prop_assert_eq!(file.flags | (flags & DIRTY), flags);
        prop_assert_eq!(file.flags & DIRTY, 0);
        file.released();
        prop_assert_eq!(file.flags & (ALLOCATED | DIRTY), 0);
    }

    #[test]
    fn a_transfer_counts_down(count: u32, done: u32, room: u32, base: u32) {
        let at = Transfer { count, done };
        prop_assert_eq!(u64::from(at.left()), u64::from(count).saturating_sub(u64::from(done)));
        prop_assert_eq!(at.part(room), at.left().min(room));
        prop_assert_eq!(at.step(room).done, done.saturating_add(room));
        prop_assert_eq!(at.short(room), count.saturating_sub(room));
        prop_assert_eq!(at.at(base).wrapping_sub(base), done);
        prop_assert_eq!(at.with(room).wrapping_sub(room), done);
    }

    #[test]
    fn seeking_moves_around_the_word(words: [u32; 8], distance: u32) {
        let file = a_file(words);
        prop_assert_eq!(Distance(distance).past(&file).wrapping_sub(distance), file.position());
        prop_assert_eq!(Ending(distance).back(Distance(distance)), 0);
    }
}
