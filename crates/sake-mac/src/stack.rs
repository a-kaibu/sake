//! 始めのスタック: 引数・環境・実行ファイルの道を、カーネルが置くのと同じ順に並べる。
//!
//! 低い方から、引数の数、引数の番地の列と 0、環境の番地の列と 0、カーネルの渡す文字列 (apple) の番地の列と 0、文字列。文字列は
//! 実行ファイルの道 (8 バイトに揃える)、引数、環境、他の apple の順 (xnu の bsd/kern/kern_exec.c の `exec_copyout_strings`)。

/// 引数と環境と、その番地の列のバイト数の上限 (ARG_MAX)。
const LIMIT: usize = 1024 * 1024;
const PATH: &[u8] = b"executable_path=";

/// プログラムに渡すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Contents<'a> {
    /// 実行ファイルの道。
    pub path: &'a [u8],
    /// 引数 (初めはプログラムの名前)。
    pub arguments: &'a [&'a [u8]],
    /// 環境 (`名前=値`)。
    pub environment: &'a [&'a [u8]],
}

/// カーネルが取ったスタック。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taken {
    /// 使える大きさ。
    pub size: u64,
    /// 塞いだ所も含めた始まり。
    pub start: u64,
}

/// 並べたスタック。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stack {
    /// 始めの RSP (引数の数の番地)。
    pub pointer: u64,
    /// `pointer` から上端までの内容。
    pub bytes: Vec<u8>,
}

/// `text` を 0 で終わらせて `area` へ足し、その位置を返す。
#[flux_rs::spec(fn(&mut Vec<u8>, &[u8]) -> usize)]
fn add(area: &mut Vec<u8>, text: &[u8]) -> usize {
    let at = area.len();
    area.extend_from_slice(text);
    area.push(0);
    at
}

/// 長さを 8 の倍数にする。
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn align(area: &mut Vec<u8>) {
    area.resize(area.len().next_multiple_of(8), 0);
}

/// 文字列と番地の列を確保する前に、道の末尾の詰め物と各文字列の終端も含めて ARG_MAX を確かめる。
fn fits(contents: Contents<'_>) -> Option<()> {
    let path = PATH.len().checked_add(contents.path.len())?.checked_add(1)?.checked_next_multiple_of(8)?;
    let count = contents.arguments.len().checked_add(contents.environment.len())?;
    // 一語につき、番地の 8 バイトと終端の 1 バイトを先に引く。
    let mut left = LIMIT.checked_sub(path)?.checked_sub(count.checked_mul(9)?)?;
    for text in contents.arguments.iter().chain(contents.environment) {
        left = left.checked_sub(text.len())?;
    }
    Some(())
}

/// 上端が `top` のスタックへ、`contents` を並べる。`taken` はカーネルが取ったスタック (ファイルが上端を決めたら `None`)。
///
/// # 契約
/// - 拒む: 引数と環境が大きすぎるか、番地が 0 を下回れば `None` @test(a_stack_too_long_is_refused)
/// - 後: 始めの RSP と、そこから `top` までの内容 @test(the_stack_reads_back_as_given)
#[must_use]
pub fn initial(top: u64, taken: Option<Taken>, contents: Contents<'_>) -> Option<Stack> {
    fits(contents)?;
    let mut area = PATH.to_vec();
    add(&mut area, contents.path);
    align(&mut area);
    let arguments: Vec<usize> = contents.arguments.iter().map(|text| add(&mut area, text)).collect();
    let environment: Vec<usize> = contents.environment.iter().map(|text| add(&mut area, text)).collect();
    let mut apple = vec![0];
    if let Some(taken) = taken {
        let Taken { size, start } = taken;
        let all = top.checked_sub(start)?;
        apple.push(add(&mut area, format!("main_stack={top:#x},{size:#x},{start:#x},{all:#x}").as_bytes()));
    }
    align(&mut area);
    let area_start = top.checked_sub(u64::try_from(area.len()).ok()?)?;
    let mut bytes = u64::try_from(arguments.len()).ok()?.to_le_bytes().to_vec();
    for list in [arguments, environment, apple] {
        for at in list {
            bytes.extend_from_slice(&area_start.checked_add(u64::try_from(at).ok()?)?.to_le_bytes());
        }
        bytes.extend_from_slice(&[0; 8]);
    }
    bytes.append(&mut area);
    let pointer = top.checked_sub(u64::try_from(bytes.len()).ok()?)?;
    Some(Stack { pointer, bytes })
}

#[cfg(test)]
mod tests;
