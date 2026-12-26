//! 試験のファイル: guest/signed_data.h の SIGNED と PLAIN (ゲストが Windows で使うものと同じバイト)。

const HEADER: &str = include_str!("../../../guest/signed_data.h");

/// 配列 `name` のバイト。
pub(crate) fn bytes(name: &str) -> Vec<u8> {
    let start = format!("{name}[] = {{");
    let (_, rest) = HEADER.split_once(&start).expect("配列がある");
    let (body, _) = rest.split_once("};").expect("配列が閉じる");
    body.split(',').map(str::trim).filter(|item| !item.is_empty()).map(|item| item.parse().expect("バイトの十進")).collect()
}
