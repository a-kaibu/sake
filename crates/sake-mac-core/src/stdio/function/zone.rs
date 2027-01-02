//! CoreFoundation の時間帯のホストの呼び出し。

/// `CFTimeZone` と `CFString` の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    /// `CFTimeZoneCopySystem`
    CopySystem,
    /// `CFTimeZoneGetName`
    GetName,
    /// `CFStringGetLength`
    GetLength,
    /// `CFStringGetCStringPtr`
    GetCStringPointer,
    /// `CFStringGetBytes`
    GetBytes,
    /// `CFRelease`
    Release,
}
