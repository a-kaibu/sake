//! クラスの名前をゲストから読み、入れ物へ書く。

use sake_kernel32_core::codepage;
use sake_num::host_len;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Halt, refuse_fault};

use super::{Class, LONGEST, Written};
use crate::answers::{le_bytes, unit_of};
use crate::cases::RegistryCase;
use crate::keys::{Keys, Stop, refused};

/// A 版のクラスを 0 まで読むバイト数。これより長いものは UNICODE_STRING に変換できない。
const LONGEST_ANSI_BYTES: usize = 0xFFFF;

impl Keys<'_> {
    /// 番地 `at` のクラスの名前 (NULL は空)。
    ///
    /// # Errors
    ///
    /// 読めないか変換できなければ [`Halt`]。長すぎれば、A 版は 32767 単位からで ERROR_INVALID_PARAMETER、65535 バイトから (W 版は 32767
    /// 単位から) は ERROR_FILENAME_EXCED_RANGE。
    pub(crate) fn class(&mut self, chars: Encoding, at: Va) -> Result<Class, Stop> {
        if at.get() == 0 {
            return Ok(Class::default());
        }
        let units = match chars {
            Encoding::Ansi => match refuse_fault(self.guest.c_string(at, LONGEST_ANSI_BYTES), RegistryCase::UnreadableName)? {
                Some(bytes) => Some(codepage::wide(&bytes, self.code_page).ok_or_else(|| refused(RegistryCase::UnconvertibleName))?),
                None => None,
            },
            Encoding::Wide => refuse_fault(self.guest.wide_string(at, LONGEST.saturating_add(1)), RegistryCase::UnreadableName)?,
        };
        let units = units.ok_or(Stop::Told(WinError::FILENAME_EXCED_RANGE))?;
        Class::new(units).ok_or(Stop::Told(WinError::INVALID_PARAMETER))
    }

    /// クラスの入れ物 `at` に、クラス `units` の `written` の分と終わりの 0 を版の文字で書く。
    ///
    /// # Errors
    ///
    /// A 版で一文字が一バイトにならないクラス (複数バイトのコードページの長さは測っていない) と、書けない入れ物。
    pub(crate) fn put_class(&mut self, chars: Encoding, at: Va, units: &[u16], written: Written) -> Result<(), Halt> {
        let kept = match written {
            Written::Nothing => return Ok(()),
            Written::Whole => units.len(),
            Written::Cut(kept) => host_len(kept),
        };
        let letters = match chars {
            Encoding::Ansi => {
                let bytes = codepage::ansi(units, self.code_page).filter(|bytes| bytes.len() == units.len()).ok_or_else(|| refused(RegistryCase::UnconvertibleString))?;
                bytes.into_iter().take(kept).collect()
            }
            Encoding::Wide => le_bytes(&units.iter().copied().take(kept).collect::<Vec<_>>()),
        };
        self.put_bytes(at, &unit_of(chars).terminated(&letters))
    }
}
