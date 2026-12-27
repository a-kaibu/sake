//! GetModuleHandleExW の旗と名前の答え (`ex_request`) の、全ての 32 ビットの値についての性質。Windows 実機との照合は
//! guest/modex.c の縦断試験。

use crate::library::Counting;
use crate::library::ExRequest;
use crate::library::Sought;
use crate::library::ex_request;

/// 8 より大きい旗だけを測っていないとし、旗 3・7・8 と、アドレスで引く旗の NULL だけを断る。引く物は旗 4 と名前が
/// NULL かだけで決まり、数え方は旗の下の 2 ビットだけで決まる。
#[kani::proof]
#[kani::unwind(1)]
fn module_ex_request_rules() {
    let flags: u32 = kani::any();
    let name: u32 = kani::any();
    let answer = ex_request(flags, name);
    assert_eq!(answer == ExRequest::Unmeasured, flags > 8);
    let by_address = (4..8).contains(&flags);
    let refused = flags == 3 || flags == 7 || flags == 8 || by_address && name == 0;
    assert_eq!(answer == ExRequest::Invalid, refused);
    if let ExRequest::Find(sought, counting) = answer {
        assert_eq!(sought == Sought::Address, by_address);
        assert_eq!(sought == Sought::Exe, !by_address && name == 0);
        assert_eq!(counting == Counting::Added, flags % 4 == 0);
        assert_eq!(counting == Counting::Pinned, flags % 4 == 1);
        assert_eq!(counting == Counting::Unchanged, flags % 4 == 2);
    }
}

/// アドレスから引いて数えない旗 (6) は、NULL の他の全てのアドレスを引き、読み込んだ数を変えない。
#[kani::proof]
#[kani::unwind(1)]
fn address_module_reply_is_bounded_to_no_refcount() {
    let address: u32 = kani::any();
    let expected = if address == 0 { ExRequest::Invalid } else { ExRequest::Find(Sought::Address, Counting::Unchanged) };
    assert_eq!(ex_request(6, address), expected);
}
