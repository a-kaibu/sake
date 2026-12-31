use super::Search;

/// EnumSurfaces の旗: 任意の旗で、受けるのは測った四つの組だけで、作れる面の列挙は CANBECREATED のときだけ。
#[kani::proof]
#[kani::unwind(1)]
fn ddraw_search_flags() {
    let flags: u32 = kani::any();
    let found = Search::of_flags(flags);
    assert_eq!(found.is_some(), flags == 0x11 || flags == 0x12 || flags == 0x14 || flags == 0x0a);
    assert_eq!(found == Some(Search::Creatable), flags & 0x18 == 0x08 && found.is_some());
}
