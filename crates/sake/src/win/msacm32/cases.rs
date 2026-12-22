//! msacm32 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// msacm32 の、扱わない使い方。
    Msacm32Case, Msacm32 {
        CrowdedGlobals = "全てのプロセスの駆動部を三つ足すか、二つあるときに外す (Windows 実機では呼び手のプロセスが異常終了する)",
        DriversRunOut = "HACMDRIVER の値が尽きた",
        OtherCodec = "ADPCM の他の圧縮の形式",
        OwnFilter = "アプリが足した駆動部へ渡すフィルター",
        OwnMemory = "アプリが足した駆動部へ渡す入れ物が取れない",
        OwnSupport = "フィルターか、ハードウェアか、非同期の変換を扱う、アプリの駆動部",
        RefusedOwnTag = "説明した数の形式の種類を答えない、アプリの駆動部",
        RemovedBuiltIn = "Windows に入っている駆動部を外す",
        StreamsRunOut = "HACMSTREAM の値が尽きた",
        SuggestedShape = "標準でない元の形式からの勧め",
        UnmeasuredAdd = "名前か知らせのウィンドウで駆動部を足す",
        UnmeasuredOwnSuggest = "PCM からの勧めを全ての駆動部が断る",
        UnmeasuredRemove = "測っていない旗の acmDriverRemove",
        UnmeasuredText = "既定のコードページに直せない説明の文字列",
        UnreadableArgs = "読めない引数",
        UnwritableOut = "書けない出力先",
    }
}
