//! MCI の答えの番号 (MCIERR_*)。

/// MCI の失敗の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Code {
    /// 開いていない装置の番号 (MCIERR_INVALID_DEVICE_ID)。
    InvalidDeviceId,
    /// 知らない旗の語 (MCIERR_UNRECOGNIZED_KEYWORD)。
    UnrecognizedKeyword,
    /// 知らない命令 (MCIERR_UNRECOGNIZED_COMMAND)。
    UnrecognizedCommand,
    /// 開いていない別名か、知らない装置の種類 (MCIERR_INVALID_DEVICE_NAME)。
    InvalidDeviceName,
    /// 開いているファイルをもう一度開く (MCIERR_DEVICE_OPEN)。
    DeviceOpen,
    /// 空の命令 (MCIERR_NO_COMMAND)。
    MissingCommand,
    /// 答えが入れ物に収まらない (MCIERR_PARAM_OVERFLOW)。
    AnswerOverflow,
    /// 要る旗が無い (MCIERR_MISSING_PARAMETER)。
    MissingParameter,
    /// 装置に無い項目 (MCIERR_UNSUPPORTED_FUNCTION)。
    UnsupportedFunction,
    /// 無いファイル (MCIERR_FILE_NOT_FOUND)。
    FileNotFound,
    /// 範囲の外の位置 (MCIERR_OUTOFRANGE)。
    OutOfRange,
    /// もう使っている別名 (MCIERR_DUPLICATE_ALIAS)。
    DuplicateAlias,
    /// 知らない項目の語 (MCIERR_BAD_CONSTANT)。
    BadConstant,
    /// 装置の名前の無い命令 (MCIERR_MISSING_DEVICE_NAME)。
    MissingDeviceName,
    /// 装置に無い時の単位 (MCIERR_BAD_TIME_FORMAT)。
    BadTimeFormat,
    /// 開いていない装置への、知らせを求める命令 (MCIERR_NOTIFY_ON_AUTO_OPEN)。
    NotifyOnAutoOpen,
    /// 今の状態ではできない命令 (MCIERR_NONAPPLICABLE_FUNCTION)。
    NonapplicableFunction,
    /// WAVE を鳴らせる装置が無い (MCIERR_WAVE_OUTPUTSUNSUITABLE)。
    NoWaveOutput,
    /// 録音できる装置が無い (MCIERR_WAVE_INPUTSUNSUITABLE)。
    NoWaveInput,
}

impl Code {
    /// 番号。
    ///
    /// # 契約
    /// - 後: MCIERR_* の番号 (0x101 から 0x148) @kani(mci_failure_codes)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Code::InvalidDeviceId => 0x101,
            Code::UnrecognizedKeyword => 0x103,
            Code::UnrecognizedCommand => 0x105,
            Code::InvalidDeviceName => 0x107,
            Code::DeviceOpen => 0x109,
            Code::MissingCommand => 0x10B,
            Code::AnswerOverflow => 0x10C,
            Code::MissingParameter => 0x111,
            Code::UnsupportedFunction => 0x112,
            Code::FileNotFound => 0x113,
            Code::OutOfRange => 0x11A,
            Code::DuplicateAlias => 0x121,
            Code::BadConstant => 0x122,
            Code::MissingDeviceName => 0x124,
            Code::BadTimeFormat => 0x125,
            Code::NotifyOnAutoOpen => 0x12C,
            Code::NonapplicableFunction => 0x12E,
            Code::NoWaveOutput => 0x146,
            Code::NoWaveInput => 0x148,
        }
    }
}

#[cfg(kani)]
mod proofs;

/// 開いている MCI の装置の番号 (上の 16 ビット) が付いた番号の文 (MCIERR_DRIVER_INTERNAL の 0x116)。sake に開いた MCI の装置は無いので、
/// 番号の装置の駆動の側は文を答えない (guest/mcierror.golden の device)。
const DRIVER_CLOSED: u32 = 0x116;

/// 番号 `error` の文を引く番号。
///
/// # 契約
/// - 後: 上の 16 ビットが 0 なら番号そのもの、他は [`DRIVER_CLOSED`] @kani(mci_error_codes_stay_in_the_table)
#[must_use]
pub const fn table_code(error: u32) -> u32 {
    if error >> 16 == 0 { error } else { DRIVER_CLOSED }
}

/// 文の資源の束の番号 (Windows は文を 16 個ずつの束の資源に置く)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bundle(u32);

impl Bundle {
    /// 番号 `code` の文のある束。
    ///
    /// # 契約
    /// - 後: 下の 4 ビットの他が同じ番号は同じ束 @kani(mci_bundles_hold_sixteen)
    #[must_use]
    pub const fn of(code: u32) -> Bundle {
        Bundle(code >> 4)
    }
}
