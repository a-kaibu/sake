use crate::library::Counting;
use crate::library::ExRequest;
use crate::library::Sought;
use crate::library::ex_request;

#[test]
fn flags_choose_what_to_find_and_how_to_count() {
    let address = 0x0040_1000;
    assert_eq!(ex_request(6, address), ExRequest::Find(Sought::Address, Counting::Unchanged));
    assert_eq!(ex_request(5, address), ExRequest::Find(Sought::Address, Counting::Pinned));
    assert_eq!(ex_request(0, address), ExRequest::Find(Sought::Name, Counting::Added));
    assert_eq!(ex_request(2, 0), ExRequest::Find(Sought::Exe, Counting::Unchanged));
    for (flags, name) in [(6, 0), (3, address), (7, address), (8, address)] {
        assert_eq!(ex_request(flags, name), ExRequest::Invalid);
    }
    for flags in [9, u32::MAX] {
        assert_eq!(ex_request(flags, address), ExRequest::Unmeasured);
    }
}
