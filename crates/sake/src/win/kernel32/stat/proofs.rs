//! ファイルの情報の欄の並び (`times`・`attribute_data`・`handle_information`) の性質。Windows 実機との照合は guest/attrex.c・
//! guest/fileinfo.c の縦断試験。

use super::wish;
use crate::svc::stamps::Wish;
use crate::win::cases::Kernel32Case;

/// 全ての時刻で: 0 は何もせず、全てのビットが立つ値は動かさず、他の負の値は拒み、残りはその時刻に決める。
#[kani::proof]
#[kani::unwind(1)]
fn file_time_wishes() {
    let time: u64 = kani::any();
    match wish(time) {
        Ok(Wish::Leave) => assert_eq!(time, 0),
        Ok(Wish::Pin) => assert_eq!(time, u64::MAX),
        Ok(Wish::Set(set)) => assert!(set == time && time != 0 && time < 1 << 63),
        Err(case) => assert!(case == Kernel32Case::UnmeasuredFileTime && time >= 1 << 63 && time != u64::MAX),
    }
}
