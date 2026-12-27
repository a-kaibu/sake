//! パイプのページの数え方と、渡した分の進み方。

use super::*;
use std::collections::VecDeque;

proptest! {
    /// 書いた分は空きの答えの通りに入り、置いたページには後の書き込みが続かず、読むと書いた順に出る。
    #[test]
    fn a_pipe_counts_its_pages(edge in prop::option::of((4060..PAGE, 1..40_usize, 1..40_usize)), rest in prop::collection::vec((0..4_u8, prop_oneof![0..40_usize, 4000..4200_usize, 0..70_000_usize], 0..5000_u64), 0..24)) {
        let mut files = files();
        let (read, write) = files.pipe().unwrap();
        // (残っている長さ、後ろに書ける長さ)
        let mut pages: VecDeque<(usize, usize)> = VecDeque::new();
        let mut inside: VecDeque<u8> = VecDeque::new();
        let mut byte = 0_u8;
        // 一つのページの終わりの近くで、読んでから書き足す。
        let edge = edge.map(|(filled, read, more)| [(0, filled, 0), (3, read, 0), (0, more, 0)]);
        for (kind, len, at) in edge.into_iter().flatten().chain(rest) {
            byte = byte.wrapping_add(1);
            let data = vec![byte; len];
            let free = PAGES.saturating_sub(pages.len());
            match kind {
                0 => {
                    let odd = len % PAGE;
                    let merged = if pages.back().is_some_and(|(_, room)| *room >= odd) { odd } else { 0 };
                    let total = merged.saturating_add(len.saturating_sub(merged).min(free.saturating_mul(PAGE)));
                    let Ok(Some(room)) = files.vacancy(write, len) else { return Err(TestCaseError::fail("空きが無い")) };
                    prop_assert_eq!(room.total, total);
                    // 途中までしか触れられなければ、写し終えたページの分だけが入る。
                    let reached = usize::try_from(at).unwrap();
                    let whole = room.whole(reached);
                    let past = reached.checked_sub(merged);
                    prop_assert_eq!(whole, past.map_or(0, |past| total.min(merged.saturating_add(past.saturating_sub(past % PAGE)))));
                    let put = data.get(..total).unwrap_or_default();
                    prop_assert_eq!(files.write_part(write, put, len), Ok(()));
                    if total < len {
                        prop_assert_eq!(files.write(write, &data), Err(Refusal::WouldBlock.into()));
                    }
                    inside.extend(put);
                    if let Some((held, room)) = pages.back_mut() {
                        (*held, *room) = (held.saturating_add(merged), room.saturating_sub(merged));
                    }
                    pages.extend(put[merged..].chunks(PAGE).map(|chunk| (chunk.len(), PAGE.saturating_sub(chunk.len()))));
                }
                1 => {
                    let first = PAGE.saturating_sub(usize::try_from(at).unwrap() % PAGE);
                    let (head, rest) = data.split_at(first.min(len));
                    let laid: Vec<&[u8]> = std::iter::once(head).chain(rest.chunks(PAGE)).filter(|page| !page.is_empty()).take(free).collect();
                    prop_assert_eq!(files.lay(write, &data, at), Ok(laid.concat().len()));
                    inside.extend(laid.concat());
                    pages.extend(laid.iter().map(|page| (page.len(), 0)));
                }
                2 => {
                    let mut out = vec![0; len];
                    let expected: Vec<u8> = inside.iter().copied().take(len.min(pages.front().map_or(0, |(held, _)| *held))).collect();
                    let blocks = inside.is_empty() && len > 0;
                    prop_assert_eq!(files.look(read, &mut out).map(|count| out[..count].to_vec()), if blocks { Err(Refusal::WouldBlock.into()) } else { Ok(expected) });
                }
                _ => {
                    let mut out = vec![0; len];
                    let mut left = len.min(inside.len());
                    let expected: Vec<u8> = inside.drain(..left).collect();
                    let blocks = pages.is_empty() && len > 0;
                    prop_assert_eq!(files.read(read, &mut out).map(|count| out[..count].to_vec()), if blocks { Err(Refusal::WouldBlock.into()) } else { Ok(expected) });
                    while let Some((held, _)) = pages.front_mut() {
                        if left < *held {
                            *held = held.saturating_sub(left);
                            break;
                        }
                        left = left.saturating_sub(*held);
                        pages.pop_front();
                    }
                }
            }
            prop_assert_eq!(files.queued(read), Some(inside.len()));
            prop_assert_eq!(files.audit(), Ok(()));
        }
    }

    /// 様子のファイルの位置は、読んだと知らせた分だけ進む。
    #[test]
    fn told_files_move_by_what_was_passed(counts in prop::collection::vec(prop_oneof![0..50_u64, any::<u64>()], 0..6)) {
        let mut files = files();
        let fd = opened(&mut files, Target::Told("meminfo", Told::Memory));
        let mut at = 0_i64;
        for count in counts {
            let next = i64::try_from(count).ok().and_then(|count| at.checked_add(count));
            prop_assert_eq!(files.told_passed(fd, count), next.map(|_| ()).ok_or(Refusal::Invalid.into()));
            at = next.unwrap_or(at);
            prop_assert_eq!(files.told_read(fd), Some((Told::Memory, at.unsigned_abs())));
            prop_assert_eq!(files.position(fd), Ok(at));
        }
    }
}
