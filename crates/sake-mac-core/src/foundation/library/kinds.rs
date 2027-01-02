//! ホストが行う `NSString` と情報のメソッドの種類。

/// `NSString` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    /// `length`
    Length,
    /// `characterAtIndex:`
    CharacterAtIndex,
    /// `UTF8String`
    Utf8String,
    /// `uppercaseString`
    UppercaseString,
    /// `lowercaseString`
    LowercaseString,
    /// `stringByAppendingString:`
    StringByAppendingString,
    /// `isEqualToString:` と `isEqual:`
    IsEqualToString,
    /// `+stringWithUTF8String:`
    StringWithUtf8String,
    /// `+stringWithFormat:`
    StringWithFormat,
    /// `hash`
    Hash,
}

/// `NSLog` と、`NSProcessInfo`・`NSBundle` のメソッド。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Info {
    /// `NSLog`
    Log,
    /// `+processInfo`
    ProcessInfo,
    /// `-processName`
    ProcessName,
    /// `+mainBundle`
    MainBundle,
    /// `-localizedStringForKey:value:table:`
    Localized,
}
