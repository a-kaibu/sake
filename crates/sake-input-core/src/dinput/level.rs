//! SetCooperativeLevel の旗の読み方。

#[cfg(test)]
mod tests;

const EXCLUSIVE: u32 = 1;
const NONEXCLUSIVE: u32 = 2;
const FOREGROUND: u32 = 4;
const BACKGROUND: u32 = 8;
const NOWINKEY: u32 = 0x10;

/// 旗とウィンドウの有無の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cooperative {
    /// DISCL_NONEXCLUSIVE | DISCL_BACKGROUND。
    Background,
    /// DISCL_NONEXCLUSIVE | DISCL_FOREGROUND。
    Foreground,
    /// 旗の組が誤り (DIERR_INVALIDPARAM)。
    Invalid,
    /// NULL のウィンドウ (E_HANDLE)。
    Windowless,
    /// 扱えない組 (E_NOTIMPL)。
    Unsupported,
    /// Windows で測っていない。
    Unmeasured,
}

/// SetCooperativeLevel の旗 `flags` の読み。`windowless` はウィンドウが NULL か。
///
/// # 契約
/// - 拒む: DISCL_EXCLUSIVE と DISCL_FOREGROUND の組は `Unmeasured`
/// - 後: 排他の二つの旗のちょうど一つと、前面の二つの旗のちょうど一つと、DISCL_NOWINKEY の有無だけでなければ `Invalid`。DISCL_NONEXCLUSIVE | DISCL_BACKGROUND の他の NULL のウィンドウは `Windowless`。DISCL_BACKGROUND と DISCL_EXCLUSIVE か DISCL_NOWINKEY の組は `Unsupported` @test(prop_only_one_flag_of_each_pair_is_accepted) @test(sake::guests dinputlevel::the_default_host_matches_windows)
#[must_use]
pub const fn cooperative(flags: u32, windowless: bool) -> Cooperative {
    if flags & !(EXCLUSIVE | NONEXCLUSIVE | FOREGROUND | BACKGROUND | NOWINKEY) != 0 {
        return Cooperative::Invalid;
    }
    match (flags & (EXCLUSIVE | NONEXCLUSIVE), flags & (FOREGROUND | BACKGROUND)) {
        (NONEXCLUSIVE, BACKGROUND) if flags & NOWINKEY == 0 => Cooperative::Background,
        (NONEXCLUSIVE, BACKGROUND) => Cooperative::Unsupported,
        (EXCLUSIVE | NONEXCLUSIVE, FOREGROUND | BACKGROUND) if windowless => Cooperative::Windowless,
        (NONEXCLUSIVE, FOREGROUND) => Cooperative::Foreground,
        (EXCLUSIVE, BACKGROUND) => Cooperative::Unsupported,
        (EXCLUSIVE, FOREGROUND) => Cooperative::Unmeasured,
        _ => Cooperative::Invalid,
    }
}
