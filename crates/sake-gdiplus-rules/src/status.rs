//! GDI+ の関数の戻り値 (`Status`)。

use sake_save::Save;

/// GDI+ の関数の戻り値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Status {
    /// Ok。
    Ok,
    /// GenericError。
    GenericError,
    /// InvalidParameter。
    InvalidParameter,
    /// OutOfMemory。
    OutOfMemory,
    /// ObjectBusy。
    ObjectBusy,
    /// InsufficientBuffer。
    InsufficientBuffer,
    /// NotImplemented。
    NotImplemented,
    /// Win32Error。
    Win32Error,
    /// WrongState。
    WrongState,
    /// FileNotFound。
    FileNotFound,
    /// ValueOverflow。
    ValueOverflow,
    /// FontFamilyNotFound。
    FontFamilyNotFound,
    /// NotTrueTypeFont。
    NotTrueTypeFont,
    /// UnsupportedGdiplusVersion。
    UnsupportedVersion,
    /// GdiplusNotInitialized。
    NotInitialized,
    /// PropertyNotFound。
    PropertyNotFound,
}

impl Status {
    /// ゲストに返す番号。
    ///
    /// # 契約
    /// - 後: Ok は 0、GenericError は 1、InvalidParameter は 2、OutOfMemory は 3、ObjectBusy は 4、InsufficientBuffer は 5、NotImplemented は 6、Win32Error は 7、WrongState は 8、FileNotFound は 10、ValueOverflow は 11、FontFamilyNotFound は 14、NotTrueTypeFont は 16、UnsupportedGdiplusVersion は 17、GdiplusNotInitialized は 18、PropertyNotFound は 19 @test(sake::guests gdipfrm::the_default_host_matches_windows) @test(sake::guests gdipmat::the_default_host_matches_windows) @test(sake::guests gdipstart::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdipfont::the_default_host_matches_windows)
    #[must_use]
    #[flux_rs::spec(fn(Status) -> u32{v: v <= 19})]
    pub const fn code(self) -> u32 {
        match self {
            Status::Ok => 0,
            Status::GenericError => 1,
            Status::InvalidParameter => 2,
            Status::OutOfMemory => 3,
            Status::ObjectBusy => 4,
            Status::InsufficientBuffer => 5,
            Status::NotImplemented => 6,
            Status::Win32Error => 7,
            Status::WrongState => 8,
            Status::FileNotFound => 10,
            Status::ValueOverflow => 11,
            Status::FontFamilyNotFound => 14,
            Status::NotTrueTypeFont => 16,
            Status::UnsupportedVersion => 17,
            Status::NotInitialized => 18,
            Status::PropertyNotFound => 19,
        }
    }
}
