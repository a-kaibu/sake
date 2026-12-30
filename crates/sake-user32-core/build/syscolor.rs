//! guest/dcstate.golden から GetSysColor の色の表を作る。

use sake_tablegen::{MARK, value_error};

/// ERROR_INVALID_PARAMETER。
const INVALID_PARAMETER: u32 = 87;

/// guest/dcstate.golden の `syscolor.NN` の行から `SYSTEM_COLORS` (GetSysColor の番号 0 からの続きの色) を作る。
/// 続きの後の番号 (と 0xFF・負の番号) は 0 で ERROR_INVALID_PARAMETER でなければならない。
pub fn system_colors(golden: &str) -> Result<String, String> {
    let mut colors = Vec::new();
    let mut ended = false;
    for line in golden.lines() {
        let Some(rest) = line.strip_prefix("syscolor.") else { continue };
        let (_, rest) = rest.split_once('=').ok_or_else(|| format!("= の無い行: {line}"))?;
        let (value, error) = value_error(rest)?;
        if error == MARK && !ended {
            colors.push(value.cast_unsigned());
        } else if (value, error) == (0, INVALID_PARAMETER) {
            ended = true;
        } else {
            return Err(format!("続きの色でも ERROR_INVALID_PARAMETER の 0 でもない行: {line}"));
        }
    }
    if colors.is_empty() || !ended {
        return Err("色の続きか、その後の ERROR_INVALID_PARAMETER の行が無い".to_owned());
    }
    let mut out = format!("/// GetSysColor の番号 0 から {} の色 (guest/dcstate.golden)。\npub const SYSTEM_COLORS: [u32; {}] = [", colors.len().saturating_sub(1), colors.len());
    for color in colors {
        out.push_str(&format!("{color:#010x}, "));
    }
    out.push_str("];\n");
    Ok(out)
}
