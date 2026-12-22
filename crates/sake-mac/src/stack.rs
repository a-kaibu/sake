//! 始めのスタック: 引数・環境・実行ファイルの道を、カーネルが置くのと同じ順に並べる。
//!
//! 低い方から、引数の数、引数の番地の列と 0、環境の番地の列と 0、カーネルの渡す文字列 (apple) の番地の列と 0、文字列。文字列は
//! 実行ファイルの道 (8 バイトに揃える)、引数、環境、他の apple の順 (xnu の bsd/kern/kern_exec.c の `exec_copyout_strings`)。

/// 引数と環境と、その番地の列のバイト数の上限 (ARG_MAX)。
const LIMIT: usize = 1024 * 1024;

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
///
/// # 契約
/// - 後: 足す前の長さ。`area` の終わりは `text` と 0
/// - 変える: area
///
/// 篩型で絞らない: 位置は `area` の元の長さで、篩型は Vec の長さを持たない
#[flux_rs::spec(fn(&mut Vec<u8>, &[u8]) -> usize)]
fn add(area: &mut Vec<u8>, text: &[u8]) -> usize {
    let at = area.len();
    area.extend_from_slice(text);
    area.push(0);
    at
}

/// 長さを 8 の倍数にする。
///
/// # 契約
/// - 後: 後ろに 0 を足して、長さは 8 の倍数
/// - 変える: area
///
/// 篩型で絞らない: 篩型は Vec の長さを持たない
#[flux_rs::spec(fn(&mut Vec<u8>))]
fn align(area: &mut Vec<u8>) {
    area.resize(area.len().next_multiple_of(8), 0);
}

/// 上端が `top` のスタックへ、`contents` を並べる。`taken` はカーネルが取ったスタック (ファイルが上端を決めたら `None`)。
///
/// # 契約
/// - 拒む: 引数と環境が大きすぎるか、番地が 0 を下回れば `None` @test(a_stack_too_long_is_refused)
/// - 後: 始めの RSP と、そこから `top` までの内容 @test(the_stack_reads_back_as_given)
///
/// 篩型で絞らない: 番地はどの値でも (下回れば None)
#[must_use]
#[flux_rs::spec(fn(u64, Option<Taken>, Contents) -> Option<Stack>)]
pub fn initial(top: u64, taken: Option<Taken>, contents: Contents<'_>) -> Option<Stack> {
    let mut area = Vec::new();
    let mut path = b"executable_path=".to_vec();
    path.extend_from_slice(contents.path);
    let path = add(&mut area, &path);
    align(&mut area);
    let arguments: Vec<usize> = contents.arguments.iter().map(|text| add(&mut area, text)).collect();
    let environment: Vec<usize> = contents.environment.iter().map(|text| add(&mut area, text)).collect();
    let used = arguments.len().checked_add(environment.len())?.checked_mul(8)?.checked_add(area.len())?;
    if used > LIMIT {
        return None;
    }
    let mut apple = vec![path];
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
