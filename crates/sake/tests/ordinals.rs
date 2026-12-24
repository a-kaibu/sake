//! Windows 実機の DLL の序数 (guest/ordinals.golden) と、互換層の序数の引き方を突き合わせる。

use sake::win::api::{Dll, ORDINALS, find};
use sake::win::leaf::Leaves;
use sake_testkit::ORDINALS_GOLDEN;

/// golden の DLL ごとの、入口のある序数とその名前。
fn measured() -> Result<Vec<(String, Vec<(u16, Option<String>)>)>, String> {
    let text = std::str::from_utf8(ORDINALS_GOLDEN).map_err(|error| format!("guest/ordinals.golden が UTF-8 でない: {error}"))?;
    let mut dlls: Vec<(String, Vec<(u16, Option<String>)>)> = Vec::new();
    for line in text.split("\r\n") {
        if let Some(entry) = line.strip_prefix(" 0x") {
            let (number, name) = entry.split_once(' ').map_or((entry, None), |(number, name)| (number, Some(name.to_owned())));
            let number = u16::from_str_radix(number.trim_start_matches('0'), 16).map_err(|error| format!("{line}: {error}"))?;
            dlls.last_mut().ok_or("序数が DLL の行より前にある")?.1.push((number, name));
        } else if let Some((dll, _)) = line.split_once(".dll ") {
            dlls.push((dll.to_owned(), Vec::new()));
        }
    }
    Ok(dlls)
}

/// 互換層の関数は、測った DLL の全ての序数で、実機の名前の関数か、名前の無い序数の関数になる。無い序数は何にもならない。
#[test]
fn every_measured_ordinal_is_answered() -> Result<(), String> {
    let dlls = measured()?;
    if dlls.len() != 9 {
        return Err(format!("測った DLL が 9 つでない: {}", dlls.len()));
    }
    for (stem, entries) in dlls {
        let Some(dll) = Dll::ALL.iter().copied().find(|dll| dll.name() == stem) else { continue };
        for number in 0..=u16::MAX {
            let entry = entries.iter().find(|(ordinal, _)| *ordinal == number);
            let nameless = ORDINALS.iter().find(|(owner, ordinal, _)| *owner == dll && *ordinal == number);
            let name = match entry {
                Some((_, Some(name))) => Some(name.as_str()),
                Some((_, None)) => nameless.map(|(_, _, name)| *name),
                None if nameless.is_some() => return Err(format!("{stem}.dll の序数 {number} は実機に無い")),
                None => None,
            };
            let expected = name.and_then(|name| find(dll, name)).map(|api| api.name);
            let got = Leaves::BUILTIN.find_symbol(dll, &sake::pe::Symbol::Ordinal(number)).map(|api| api.name);
            if got != expected {
                return Err(format!("{stem}.dll の序数 {number} が {got:?} で、実機の {expected:?} と違う"));
            }
        }
    }
    Ok(())
}
