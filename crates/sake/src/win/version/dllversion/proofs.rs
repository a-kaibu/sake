//! DllGetVersion の書く語の規則 (`words`) の、任意の大きさと版についての性質。Windows 実機との照合は guest/shlmisc.c の縦断試験。

use super::{DllVersion, words};

/// 答えるのは 20 と 32 だけで、書く長さは cbSize を足すと頼まれた大きさに等しい (構造体の外へ書かない)。ullVersion は版の 4 語を失わない。
#[kani::proof]
#[kani::unwind(1)]
fn dll_version_words() {
    let size: u32 = kani::any();
    let version = DllVersion { file: kani::any(), platform: kani::any() };
    match words(size, version) {
        Some((words, count)) => {
            assert!((size == 20 || size == 32) && count as u32 * 4 + 4 == size);
            let [major, minor, build, platform, flags, low, high] = words;
            let [first, second, third, fourth] = version.file;
            assert!(major == u32::from(first) && minor == u32::from(second) && build == u32::from(third));
            assert!(platform == version.platform && flags == 0);
            assert!(high >> 16 == u32::from(first) && high & 0xFFFF == u32::from(second));
            assert!(low >> 16 == u32::from(third) && low & 0xFFFF == u32::from(fourth));
        }
        None => assert!(size != 20 && size != 32),
    }
}
