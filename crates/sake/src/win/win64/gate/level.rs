//! 32 ビットと 64 ビットの間の、段と引数の写し方。

use super::*;

/// 呼び合いの段。一つの段は、内側の関数が戻るまで外側の状態を持つ。
#[derive(Debug, Save)]
pub(in crate::win::win64) enum Level {
    /// 32 ビットの関数の中。`esp` は呼ぶ前の 32 ビットのスタック。
    Flat {
        /// 戻ったときの続き。
        after: After,
        /// 呼ぶ前の 32 ビットのスタック。
        esp: u32,
    },
    /// 32 ビットの関数が呼んだ x64 の手続きの中。戻るまで、外側の x64 のコードの止まった所を持つ。
    Called {
        /// 止まった番地。
        rip: u64,
        /// 止まったときのスタック。
        rsp: u64,
        /// ウィンドウの手続きのように、答えが番地の幅の符号つきの値の呼び出しか。
        signed: bool,
    },
    /// 例外か終わり。x64 のコードへは戻らない。
    Leaving,
    /// ベクタ化された例外のハンドラの中 ([`super::exception`])。
    Vectored {
        /// 呼んでいる登録の番号。
        number: u32,
        /// 渡した EXCEPTION_POINTERS の番地。
        pointers: u64,
        /// 配っている例外。
        exception: crate::end::Exception,
    },
}

/// 32 ビットの関数が戻ったときの続き。
#[derive(Debug, Save)]
pub(in crate::win::win64) enum After {
    /// スレッドの初めの、32 ビットの仕事が済んだ。
    Start {
        /// x64 の `(start, parameter)`。初めの仕事の中で呼ぶ x64 の DllMain がレジスタを使うので、走り始める前に置き直す。
        entry: Option<(Va, Va)>,
    },
    /// 両方の幅の引数を受ける関数が戻った。EDX:EAX を RAX にする。
    Portable,
    /// 両方の幅の引数を受ける関数の行が戻った ([`portable_answer`] の値を RAX にする)。
    PortableRow(&'static Api),
}

/// 両方の幅の引数を受ける関数の行 `spec` が `returned` で戻ったときの RAX。32 ビットのプログラムも呼ぶ行は、型情報の表の答えの種類の通りに
/// 広げる (ハンドルと符号つきの整数は符号を広げる)。番地の幅の値を返す行、x64 だけの行と型情報の表に無い関数、構造体への番地を返す関数
/// (gethostbyname など。並べた構造体は処理の関数が番地の幅で書く) は、処理の関数が 64 ビットで答えた EDX:EAX。
///
/// # 契約
/// - 拒む: 答えが小数なら `None`
/// - 後: 上の通り @test(sake::win64 every_listed_function_is_called)
pub(super) fn portable_answer(spec: &Api, returned: call::Returned) -> Option<u64> {
    let listed = match spec.widths {
        Widths::Both => function(spec.module.name(), spec.name).and_then(|function| function.answer),
        Widths::BothAddressAnswer | Widths::Narrow | Widths::Wide => None,
    };
    match listed {
        Some(Value::Pointed(_)) | None => Some(call::joined(returned)),
        Some(value) => call::answer(Some(value), returned),
    }
}

/// 番地 `rip` の命令が触れる番地 `addr` を、イメージとスタックを置く 32 ビットの空間の番地にする。
///
/// # 契約
/// - 拒む: 4 GiB から先なら [`Unsupported::WideAddress`] @test(sake::win64 an_exception_in_x64_code_ends_the_process)
/// - 後: 同じ番地
pub(in crate::win::win64) fn near(rip: u64, addr: u64) -> Result<u32, End> {
    u32::try_from(addr).map_err(|_| End::Unsupported(Unsupported::WideAddress { rip, addr }))
}

/// x64 の CPU の例外 `trap` を、同じ番号の例外になる 32 ビットの CPU の例外にする。
///
/// # 契約
/// - 後: #GP と #SS は番地の無いアクセス違反、他は同じ例外 @test(sake::win64 an_exception_in_x64_code_ends_the_process)
pub(super) const fn narrow_trap(trap: Trap) -> sake_cpu::inst::Trap {
    use sake_cpu::inst::Trap as Narrow;
    match trap {
        Trap::DivideError(error) => Narrow::DivideError(error),
        Trap::InvalidOpcode => Narrow::InvalidOpcode,
        Trap::Privileged => Narrow::Privileged,
        Trap::TooLong | Trap::Protection | Trap::Stack => Narrow::Protection,
        Trap::SimdError(raised) => Narrow::SimdError(raised),
        Trap::FloatError(pending) => Narrow::FloatError(pending),
        Trap::Breakpoint => Narrow::Breakpoint,
        Trap::Interrupt(vector) => Narrow::Interrupt(vector),
        Trap::SingleStep => Narrow::SingleStep,
        Trap::Int1 => Narrow::Int1,
    }
}

/// スレッド環境の語を `from` から `to` へ写す。
///
/// # 契約
/// - 拒む: どちらかに触れられないか、kome の失敗なら `End`
/// - 後: `to` の語は `from` の語 @test(sake::guests x64call::the_default_host_matches_windows)
/// - 失敗: 変えうる env — 理由を覚える
#[flux_rs::spec(fn(ProcessId, &mut Env, Va, Va) -> Result<(), End>)]
pub(in crate::win::win64) fn copy_word(process: ProcessId, env: &mut Env<'_>, from: Va, to: Va) -> Result<(), End> {
    abi::batch(process, env, |memory| {
        let value = memory.read_u32(from)?;
        memory.write_u32(to, value)
    })?
    .map_err(|_| state("スレッド環境の最後のエラーを写せない"))
}
