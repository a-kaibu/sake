//! プロパティシートのページの欄の形。

pub mod calls;
pub mod redirect;
pub mod startpage;

use sake_save::Save;

/// PROPSHEETPAGE の初めの版の大きさ。
pub const SMALLEST: u32 = 40;

/// PROPSHEETPAGE の受け取る最大の大きさ。
const LARGEST: u32 = 4096;

/// PROPSHEETPAGEW を写すときに残す旗。
const FLAGS_WIDE: u32 = 0x0000_3FFF;

/// PROPSHEETPAGEW の写しに書く旗。
///
/// # 契約
/// - 後: 下の 14 ビットだけの旗 @test(sake-comctl32-core::sheet tests::wide_copies_keep_the_low_flags)
#[must_use]
pub const fn narrowed(flags: u32) -> u32 {
    flags & FLAGS_WIDE
}

/// 参照の数に足す数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Counted(pub u32);

/// 数 `value` に `by` を足した参照の数。
///
/// # 契約
/// - 後: 32 ビットで回り込む和 (-1 を足せば一つ減る) @test(sake-comctl32-core::sheet tests::counting_up_and_down_returns)
#[must_use]
pub const fn recounted(value: u32, Counted(by): Counted) -> u32 {
    value.wrapping_add(by)
}

/// 受け取る旗。
pub const FLAGS_KNOWN: u32 = 0x0007_FFFF;

/// ひな型を番地で渡す (PSP_DLGINDIRECT)。
pub const PSP_DLGINDIRECT: u32 = 0x0001;

/// アイコンの欄を使う (PSP_USEICONID)。
pub const PSP_USEICONID: u32 = 0x0004;

/// 題名の欄を使う (PSP_USETITLE)。
pub const PSP_USETITLE: u32 = 0x0008;

/// 親の数を足し引きする (PSP_USEREFPARENT)。
pub const PSP_USEREFPARENT: u32 = 0x0040;

/// 呼び返しを呼ぶ (PSP_USECALLBACK)。
pub const PSP_USECALLBACK: u32 = 0x0080;

/// 見出しの欄を使う (PSP_USEHEADERTITLE)。
pub const PSP_USEHEADERTITLE: u32 = 0x1000;

/// 小見出しの欄を使う (PSP_USEHEADERSUBTITLE)。
pub const PSP_USEHEADERSUBTITLE: u32 = 0x2000;

/// 欄の位置: dwFlags。
pub const AT_FLAGS: u32 = 4;

/// 欄の位置: pszTemplate。
pub const AT_TEMPLATE: u32 = 12;

/// 欄の位置: pszIcon。
pub const AT_ICON: u32 = 16;

/// 欄の位置: pszTitle。
pub const AT_TITLE: u32 = 20;

/// 欄の位置: pfnCallback (次の語が pcRefParent)。
pub const AT_CALLBACK: u32 = 32;

/// 欄の位置: pszHeaderTitle。
pub const AT_HEADING: u32 = 40;

/// 欄の位置: pszHeaderSubTitle。
pub const AT_SUBHEADING: u32 = 44;

/// 壊すときに使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Duties {
    /// dwFlags。
    pub flags: u32,
    /// pfnCallback。
    pub callback: u32,
    /// pcRefParent。
    pub references: u32,
}

impl Duties {
    /// 呼び返しを呼ぶなら、その番地。
    ///
    /// # 契約
    /// - 拒む: PSP_USECALLBACK の旗が無いか、番地が 0 なら `None`
    /// - 後: その番地 @kani(sheet_page_calls) @test(sake::guests proppagew::the_default_host_matches_windows)
    #[must_use]
    pub const fn call(&self) -> Option<u32> {
        if self.flags & PSP_USECALLBACK != 0 && self.callback != 0 { Some(self.callback) } else { None }
    }

    /// 親の数を足し引きするなら、その番地。
    ///
    /// # 契約
    /// - 拒む: PSP_USEREFPARENT の旗が無いか、番地が 0 なら `None`
    /// - 後: その番地 @kani(sheet_page_calls) @test(sake::guests proppagew::the_default_host_matches_windows)
    #[must_use]
    pub const fn counted(&self) -> Option<u32> {
        if self.flags & PSP_USEREFPARENT != 0 && self.references != 0 { Some(self.references) } else { None }
    }
}

/// PROPSHEETPAGE の始めの欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 大きさ。
    pub size: u32,
    /// 旗。
    pub flags: u32,
}

/// 渡された記述でページを作るか。
///
/// # 契約
/// - 後: 大きさが 40 から 4096 で、旗が下の 19 ビットに収まれば真 @kani(sheet_page_shape) @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
#[must_use]
pub const fn acceptable(Header { size, flags }: Header) -> bool {
    SMALLEST <= size && size <= LARGEST && flags & !FLAGS_KNOWN == 0
}

/// 旗 `flags` で写す文字列の欄の位置 (使わない所は `None`)。
///
/// # 契約
/// - 後: ひな型は PSP_DLGINDIRECT が無ければ、アイコン・題名・見出し・小見出しは旗があれば。欄は大きさ 48 までに収まる @kani(sheet_page_shape) @test(sake::guests proppage::the_default_host_matches_windows) @test(sake::guests proppagew::the_default_host_matches_windows)
#[must_use]
pub const fn text_fields(flags: u32) -> [Option<u32>; 5] {
    [
        if flags & PSP_DLGINDIRECT == 0 { Some(AT_TEMPLATE) } else { None },
        if flags & PSP_USEICONID != 0 { Some(AT_ICON) } else { None },
        if flags & PSP_USETITLE != 0 { Some(AT_TITLE) } else { None },
        if flags & PSP_USEHEADERTITLE != 0 { Some(AT_HEADING) } else { None },
        if flags & PSP_USEHEADERSUBTITLE != 0 { Some(AT_SUBHEADING) } else { None },
    ]
}

pub mod layout;
pub mod template;
pub mod wizard;

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
pub mod dialog;
