//! 指す先の形が番地の幅で違う引数。

#[cfg(test)]
mod tests;

use sake_mem::guest::Va;
use sake_win64::types::structure;

use super::{Class, Lost, Portable};
use crate::args::FromArg;
use crate::word::Word;

/// 指す先の形が番地の幅で違う引数の型を作る。番地と幅を持ち、32 ビットの呼び出しは `narrow` で作る。
macro_rules! width_shaped {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {$(
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq, sake_save::Save)]
        pub struct $name {
            at: Va,
            width: Word,
        }

        impl $name {
            /// 32 ビットの形のもの。
            #[must_use]
            pub const fn narrow(at: Va) -> Self {
                Self { at, width: Word::Narrow }
            }

            /// 指す先の番地。
            #[must_use]
            pub const fn at(self) -> Va {
                self.at
            }

            /// プログラムの番地の幅。
            #[must_use]
            pub const fn width(self) -> Word {
                self.width
            }
        }

        impl FromArg for $name {
            fn from_arg(word: u32) -> Self {
                Self::narrow(Va::new(word))
            }
        }

        impl Portable for $name {
            const CLASS: Class = Class::Full;

            fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
                Class::Address.word(slot).map(|at| Self { at: Va::new(at), width })
            }
        }
    )+};
}

width_shaped! {
    /// COM のインターフェイスを指す引数。指す先の物の仮想関数の表と、表の中の番地が番地の幅。
    InterfaceAt,
    /// TOUCHINPUT の列を指す引数。hSource と dwExtraInfo が番地の幅なので、一つの大きさは幅で決まる。
    TouchInputsAt,
    /// GESTUREINFO を指す引数。hwndTarget が番地の幅なので、大きさと後ろの欄の場所は幅で決まる。
    GestureInfoAt,
    /// SHELLEXECUTEINFO を指す引数。文字列とハンドルの欄が番地の幅で、後の欄の場所もずれる。
    ShellExecuteAt,
    /// BROWSEINFO を指す引数。番地とハンドルと lParam が番地の幅で、後ろの欄の場所もずれる。
    BrowseInfoAt,
    /// GdiplusStartupInput を指す引数。DebugEventCallback が番地の幅なので、後ろの欄の場所がずれる。
    GdiplusInputAt,
    /// GdiplusStartupOutput の書き戻し先。欄は関数の番地なので、番地の幅で大きさが違う。
    GdiplusOutputAt,
    /// IMAGEINFO を指す引数。二つのビットマップのハンドルが番地の幅で、枠の位置は幅で決まる。
    ImageInfoAt,
    /// IMAGELISTDRAWPARAMS を指す引数。並びと DC が番地の幅なので、後ろの欄の場所と大きさは幅で決まる。
    DrawParamsAt,
    /// MMIOINFO を指す引数。pIOProc・htask・入れ物の番地と hmmio が番地の幅。
    MmioInfoAt,
    /// WAVEHDR を指す引数。lpData・dwUser・lpNext・reserved が番地の幅なので、欄の場所は幅で決まる。
    WaveHeaderAt,
    /// STATSTG の書き戻し先。pwcsName が番地の幅なので、後ろの欄の場所は幅で決まる。
    StatStgAt,
    /// DSBUFFERDESC を指す引数。lpwfxFormat が番地の幅なので、後ろの欄の場所と大きさは幅で決まる。
    DsBufferDescAt,
    /// DSBPOSITIONNOTIFY の列を指す引数。hEventNotify が番地の幅なので、一組の大きさは幅で決まる。
    DsNotifiesAt,
    /// ACMSTREAMHEADER を指す引数。dwUser・pbSrc・pbDst などが番地の幅で、後ろの欄の場所は幅で決まる。
    StreamHeaderAt,
    /// PROPVARIANT を指す引数。値の欄が番地の幅の二語分なので、大きさと二番目の語の場所は幅で決まる。
    PropVariantAt,
    /// SOLE_AUTHENTICATION_SERVICE の列を指す引数。要素の欄が番地の幅。
    AuthServicesAt,
    /// SAFEARRAY を指す引数。pvData が番地の幅なので、欄の場所は幅で決まる。
    SafeArrayAt,
    /// acmFormatSuggest の写す先。形式の形は同じだが、x64 は 0 バイトの写す先を引数の検めで断る。
    SuggestedAt,
    /// ACMDRIVERDETAILS の書き戻し先。hicon が番地の幅なので、後ろの文字の欄の場所は幅で決まる。
    DriverDetailsAt,
    /// MIXERLINEA を指す引数。dwUser が番地の幅なので、後ろの欄の場所は幅で決まる。
    MixerLineAt,
    /// MIXERLINECONTROLSA を指す引数。pamxctrl が番地の幅。
    MixerControlsAt,
    /// MIXERCONTROLDETAILS を指す引数。hwndOwner と paDetails が番地の幅。
    MixerDetailsAt,
    /// MCI の構造体の命令の引数を指す。dwCallback などの欄が番地の幅なので、後ろの欄の場所は幅で決まる。
    MciParamsAt,
    /// SECURITY_ATTRIBUTES を指す引数。構造体の形は番地の幅で違う (記述子の欄が 4 バイトか 8 バイト) ので、欄の場所はこの型が持つ。
    SecurityIn,
    /// CREDENTIAL を指す引数。番地の欄の幅が違う。
    CredentialAt,
    /// CREDENTIAL_TARGET_INFORMATION を指す引数。番地の欄の幅が違う。
    TargetInformationAt,
    /// EXPLICIT_ACCESS の並びを指す引数。番地の欄の幅が違う。
    ExplicitAccessAt,
    /// HANDLE の並びを指す引数。要素の大きさは番地の幅で違う。
    HandlesIn,
    /// SYSTEM_INFO の書き戻し先。番地とマスクの欄は幅で違う。
    SystemInfoOut,
    /// STARTUPINFO の書き戻し先。番地とハンドルの欄は幅で違う。
    StartupInfoOut,
    /// CreateProcess の読む STARTUPINFO を指す引数。番地とハンドルの欄は幅で違う。
    StartupInfoIn,
    /// PROCESS_INFORMATION の書き戻し先。ハンドルの欄は番地の幅。
    ProcessInformationOut,
    /// VARIANT の番地。全体の長さは幅で違うが、種類と値の欄の位置は同じ。
    VariantAt,
    /// IO_STATUS_BLOCK の番地。欄の幅が違う。
    IoStatusAt,
    /// DMO_MEDIA_TYPE の番地。持ち主と書式の番地の欄の幅で、後ろの欄の場所と全体の長さが違う。
    MediaTypeAt,
    /// WINHTTP_CURRENT_USER_IE_PROXY_CONFIG の書き戻し先。番地の欄の幅が違う。
    IeProxyOut,
    /// SCRIPT_TABDEF を指す引数。タブの位置の番地の欄の幅が違う。
    TabDefAt,
    /// SHFILEOPSTRUCT を指す引数。32 ビットは詰めて並び、64 ビットは番地の幅に揃う。
    FileOpAt,
    /// SHFILEINFO の書き戻し先。hIcon の幅で後ろの欄の場所が違う。
    FileInfoAt,
    /// fd_set を指す引数。ソケットの番号の大きさが幅で違う。
    FdSetAt,
    /// WSADATA の書き戻し先。番地の欄があるので、欄の順と長さが幅で違う。
    WsaDataOut,
    /// ADDRINFOA を指す引数。番地の欄の幅が違う。
    AddrInfoAt,
    /// BP_PAINTPARAMS を指す引数。番地の欄の幅が違う。
    PaintParamsAt,
    /// FDSA の番地。配列の番地の欄の大きさが違うので、全体の長さと後の欄の場所が幅で違う。
    FdsaAt,
    /// URL_COMPONENTS の番地。番地の欄の幅で、欄の場所と全体の長さが違う。
    UrlComponentsAt,
    /// 文字列の番地の並びを指す引数。一つの番地の幅が違う。
    StringListAt,
    /// DNS_RECORD を指す引数。番地の欄の大きさが違うので、欄の場所が幅で違う。
    DnsRecordAt,
    /// SYSTEM_LOGICAL_PROCESSOR_INFORMATION_EX の書き戻し先。中の番地の幅の欄がある。
    ProcessorInfoAt,
    /// CRITICAL_SECTION の番地。
    SectionAt,
    /// OVERLAPPED の番地。欄の位置は幅で違う。
    OverlappedAt,
    /// プログラムの関数の番地。呼ぶ形は幅で違う。
    CodeAt,
    /// MSG の番地。長さと欄の位置は幅で違う。
    MsgAt,
    /// WNDCLASS と WNDCLASSEX の番地。番地とハンドルの欄は幅で違う。
    WndClassIn,
    /// FLASHWINFO を指す引数。HWND の欄の大きさと場所が番地の幅で違う。
    FlashInfoIn,
    /// ICONINFO の番地。二つのビットマップの欄は幅で違う。
    IconInfoIn,
    /// ICONINFO の書き戻し先。二つのビットマップの欄は幅で違う。
    IconInfoOut,
    /// PAINTSTRUCT の番地。HDC の欄が幅で違うので、後の欄の場所もずれる。
    PaintStructAt,
    /// BCRYPT_PKCS1_PADDING_INFO・BCRYPT_PSS_PADDING_INFO・BCRYPT_OAEP_PADDING_INFO を指す引数。番地の欄の幅が違う。
    PaddingAt,
    /// PROCESS_MEMORY_COUNTERS の書き戻し先。大きさの欄は番地の幅。
    MemoryCountersOut,
    /// NCryptGetProperty と NCryptSetProperty の値の番地。ハンドルが値のプロパティの大きさは幅で違う。
    PropertyAt,
    /// BCryptBufferDesc と NCryptBufferDesc を指す引数。番地の欄の幅が違う。
    BufferListAt,
}

impl WndClassIn {
    /// 型情報の表の構造体 `name` の、呼んだ幅での大きさ。表に無ければ `None`。
    ///
    /// # 契約
    /// - 後: 32 ビットと 64 ビットのそれぞれの大きさ @test(a_window_class_is_read_at_its_width)
    #[must_use]
    pub fn size(self, name: &str) -> Option<usize> {
        structure(name).map(|layout| match self.width {
            Word::Narrow => layout.narrow,
            Word::Wide => layout.wide,
        })
    }

    /// 読んだ `bytes` を、32 ビットの構造体 `name` の並びにする。表に無い名前と、長さが違うものは [`Lost::Length`]。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらない番地か値なら [`Lost`] @test(a_window_class_is_read_at_its_width)
    /// - 後: 32 ビットの呼び出しのものはそのまま @test(a_window_class_is_read_at_its_width)
    pub fn narrowed(self, name: &str, bytes: Vec<u8>) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(bytes),
            Word::Wide => structure(name).ok_or(Lost::Length)?.to_narrow(&bytes),
        }
    }
}

impl IconInfoIn {
    /// 呼んだ幅の ICONINFO の大きさ。型情報の表に無ければ `None`。
    ///
    /// # 契約
    /// - 後: 32 ビットは 20、64 ビットは 32 @test(icon_info_is_read_at_its_width)
    #[must_use]
    pub fn size(self) -> Option<usize> {
        structure("ICONINFO").map(|layout| match self.width {
            Word::Narrow => layout.narrow,
            Word::Wide => layout.wide,
        })
    }

    /// 読んだ `bytes` を 32 ビットの ICONINFO の並びにする。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、32 ビットに収まらないハンドルなら [`Lost`] @test(icon_info_is_read_at_its_width)
    /// - 後: 32 ビットの呼び出しのものはそのまま @test(icon_info_is_read_at_its_width)
    pub fn narrowed(self, bytes: Vec<u8>) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(bytes),
            Word::Wide => structure("ICONINFO").ok_or(Lost::Length)?.to_narrow(&bytes),
        }
    }
}

impl IconInfoOut {
    /// 32 ビットの ICONINFO の並び `narrow` を、呼んだ幅で書くバイトにする。
    ///
    /// # 契約
    /// - 拒む: `narrow` が構造体の長さでなければ [`Lost::Length`] @test(icon_info_is_written_at_its_width)
    /// - 後: 32 ビットの呼び出しにはそのまま、64 ビットには欄を広げた並び @test(icon_info_is_written_at_its_width)
    pub fn encoded(self, narrow: &[u8]) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(narrow.to_vec()),
            Word::Wide => {
                let layout = structure("ICONINFO").ok_or(Lost::Length)?;
                let mut wide = vec![0; layout.wide];
                layout.to_wide(narrow, &mut wide)?;
                Ok(wide)
            }
        }
    }
}

impl PaintStructAt {
    /// 32 ビットの PAINTSTRUCT の先頭 `head` (rgbReserved の前まで) を、呼んだ幅で書くバイトにする。
    ///
    /// # 契約
    /// - 拒む: `head` が構造体より長ければ [`Lost::Length`] @test(a_paint_struct_is_written_at_its_width)
    /// - 後: 32 ビットの呼び出しには `head` のまま (rgbReserved は書かない)。64 ビットには残りを 0 にした構造体の全体 @test(a_paint_struct_is_written_at_its_width)
    pub fn encoded(self, head: &[u8]) -> Result<Vec<u8>, Lost> {
        match self.width {
            Word::Narrow => Ok(head.to_vec()),
            Word::Wide => {
                let layout = structure("PAINTSTRUCT").ok_or(Lost::Length)?;
                let mut narrow = vec![0; layout.narrow];
                narrow.get_mut(..head.len()).ok_or(Lost::Length)?.copy_from_slice(head);
                let mut wide = vec![0; layout.wide];
                layout.to_wide(&narrow, &mut wide)?;
                Ok(wide)
            }
        }
    }
}

impl SecurityIn {
    /// NULL か。
    #[must_use]
    pub const fn is_null(self) -> bool {
        self.at.get() == 0
    }
}

impl HandlesIn {
    /// 一つの要素のバイト数。
    #[must_use]
    pub const fn stride(self) -> usize {
        match self.width {
            Word::Narrow => 4,
            Word::Wide => 8,
        }
    }

    /// 読んだバイト `bytes` のハンドルの並び。64 ビットの要素は下の 32 ビットがハンドル。
    #[must_use]
    pub fn handles(self, bytes: &[u8]) -> Vec<u32> {
        bytes.chunks_exact(self.stride()).filter_map(|element| element.first_chunk()).map(|low| u32::from_le_bytes(*low)).collect()
    }
}
