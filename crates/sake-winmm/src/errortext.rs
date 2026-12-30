//! waveOut と MCI のエラーの文の関数の表。処理は [`sake_winmm_core::errortext`]。

use sake::win::api::{Api, api};
use sake_winmm_core::errortext::{mci_get_error_string_a, mci_get_error_string_w, wave_out_get_error_text_a, wave_out_get_error_text_w};

use super::views::{guest, texts};

/// エラーの文の関数。
pub static APIS: [Api; 4] = [
    api!(Winmm, "mciGetErrorStringA", pure(guest) mci_get_error_string_a, loads Unmeasured),
    api!(Winmm, "mciGetErrorStringW", pure(guest) mci_get_error_string_w, loads Unmeasured),
    api!(Winmm, "waveOutGetErrorTextA", pure(texts) wave_out_get_error_text_a, loads Unmeasured),
    api!(Winmm, "waveOutGetErrorTextW", pure(texts) wave_out_get_error_text_w, loads Unmeasured),
];
