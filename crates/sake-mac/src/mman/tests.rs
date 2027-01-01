use kome::{AddrWidth, InstanceId, Kernel, Limits};
use sake_files::store::InMemory;
use sake_files::{Access, Create, Identity, LastLink, Open, Path, Process, Rules, Start, Status, Time};
use sake_guestmem::region::VecRegion;
use sake_geom::Span;
use sake_process::space::Spaces;

use super::request::SEARCH_LOWEST;
use super::*;

/// 内容を待つページが全て無くなった対応づけの出どころは、残らない。
#[test]
fn sources_last_as_long_as_their_pages() {
    let identity = Identity { user: 501, group: 20 };
    let mut files = Files::new(Rules::MACOS, Start { process: Process(2), identity, root: identity, mode: 0o700, mask: 0, descriptors: 8, now: Time::default() }, InMemory::new(1 << 20));
    let how = Open { access: Access::ReadWrite, status: Status::NONE, create: Create::New(0o600), link: LastLink::Follow, truncate: false, directory: false, largest: None, close_on_exec: false, kept: 0 };
    let fd = files.open(Path::here(b"f"), how).unwrap();
    let (mut spaces, process) = Spaces::alone(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
    let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut Layout::new(SEARCH_LOWEST) };
    let request = Request { at: 0, size: 2 * PAGE_BYTES, protection: PROT_READ, flags: 2, fd, offset: 0 };
    let (first, second) = (memory.map(&mut files, request).unwrap(), memory.map(&mut files, request).unwrap());
    let numbers = |memory: &ProcessMemory<'_, VecRegion>| memory.layout.sources.iter().map(|source| source.number).collect::<Vec<_>>();
    assert_eq!(numbers(&memory), [0, 1]);
    // 半分だけ外しても、残りのページが内容を待つ
    memory.unmap(Span { start: first, len: PAGE_BYTES }).unwrap();
    assert_eq!(numbers(&memory), [0, 1]);
    memory.unmap(Span { start: first + PAGE_BYTES, len: PAGE_BYTES }).unwrap();
    assert_eq!(numbers(&memory), [1]);
    // 空いた番号から使う
    assert_eq!(memory.map(&mut files, request), Ok(first));
    assert_eq!(numbers(&memory), [1, 0]);
    memory.unmap(Span { start: first, len: second + 2 * PAGE_BYTES - first }).unwrap();
    assert_eq!(numbers(&memory), []);
}

proptest::proptest! {
    /// 二頁の対応の中は受け、外へ出る範囲は EINVAL、page zero は ENOMEM。
    #[test]
    fn advice_is_taken_over_mapped_pages(offset in 0..2 * PAGE_BYTES, len in 0..4 * PAGE_BYTES) {
        let identity = Identity { user: 501, group: 20 };
        let mut files = Files::new(Rules::MACOS, Start { process: Process(2), identity, root: identity, mode: 0o700, mask: 0, descriptors: 8, now: Time::default() }, InMemory::new(1 << 20));
        let (mut spaces, process) = Spaces::alone(Kernel::new(InstanceId::new(1), Limits::DEFAULT).unwrap().0, VecRegion::default(), AddrWidth::Bits64).unwrap();
        let mut memory = ProcessMemory { space: spaces.of(process), layout: &mut Layout::new(SEARCH_LOWEST) };
        let request = Request { at: 0, size: 2 * PAGE_BYTES, protection: PROT_READ, flags: 0x1002, fd: -1, offset: 0 };
        let at = memory.map(&mut files, request).unwrap();
        let answer = memory.advisable(Span { start: at.wrapping_add(offset), len });
        let inside = len == 0 || offset.saturating_add(len).next_multiple_of(PAGE_BYTES) <= 2_u64.saturating_mul(PAGE_BYTES);
        proptest::prop_assert_eq!(answer, Ok(if inside { None } else { Some(22) }));
        proptest::prop_assert_eq!(memory.advisable(Span { start: 1, len: len.saturating_add(1) }), Ok(Some(12)));
    }
}
