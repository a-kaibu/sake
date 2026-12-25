//! GDI+ の関数の戻り値 (`Status`)。

use sake_save::Save;
use sake::win::Reply;

/// GDI+ の関数の戻り値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Status {
    /// Ok。
    #[save(1)]
    Ok,
    /// GenericError。
    #[save(2)]
    GenericError,
    /// InvalidParameter。
    #[save(3)]
    InvalidParameter,
    /// OutOfMemory。
    #[save(4)]
    OutOfMemory,
    /// ObjectBusy。
    #[save(5)]
    ObjectBusy,
    /// InsufficientBuffer。
    #[save(6)]
    InsufficientBuffer,
    /// NotImplemented。
    #[save(7)]
    NotImplemented,
    /// Win32Error。
    #[save(8)]
    Win32Error,
    /// WrongState。
    #[save(9)]
    WrongState,
    /// FileNotFound。
    #[save(10)]
    FileNotFound,
    /// ValueOverflow。
    #[save(11)]
    ValueOverflow,
    /// FontFamilyNotFound。
    #[save(12)]
    FontFamilyNotFound,
    /// NotTrueTypeFont。
    #[save(13)]
    NotTrueTypeFont,
    /// UnsupportedGdiplusVersion。
    #[save(14)]
    UnsupportedVersion,
    /// GdiplusNotInitialized。
    #[save(15)]
    NotInitialized,
}

impl Status {
    /// ゲストに返す番号。
    ///
    /// # 契約
    /// - 後: Ok は 0、GenericError は 1、InvalidParameter は 2、OutOfMemory は 3、ObjectBusy は 4、InsufficientBuffer は 5、NotImplemented は 6、Win32Error は 7、WrongState は 8、FileNotFound は 10、ValueOverflow は 11、FontFamilyNotFound は 14、NotTrueTypeFont は 16、UnsupportedGdiplusVersion は 17、GdiplusNotInitialized は 18 @test(sake::guests gdipmat::the_default_host_matches_windows) @test(sake::guests gdipstart::the_default_host_matches_windows) @test(sake::guests gdipfam::the_default_host_matches_windows) @test(sake::guests gdipfont::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Status) -> u32{v: v <= 18})]
    pub(super) const fn code(self) -> u32 {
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
        }
    }

    /// 番号を返す答え。
    pub(super) const fn reply(self) -> Reply {
        Reply::Return(self.code())
    }
}
