//! d3dcompiler_47 の関数が止める、扱わない使い方。台帳 docs/apis.toml は列挙子の名前で照合する。

cases! {
    /// d3dcompiler_47 の、扱わない使い方。
    D3dcompilerCase, D3dcompiler {
        NotBlob = "ID3DBlob でないポインタ",
        NotReflection = "反映か、その中のオブジェクトでないポインタ",
        BrokenReflection = "区画の外を指す位置か、無い番号の命令か、長さ 0 の宣言のある入れ物の反映 (Windows は確かめずに隣のメモリを読むか、止まらない)",
        SlotsWithoutResources = "反映の情報の無いシェーダーのインターフェイスの数 (Windows は書いていないメモリを返す)",
        OldProgram = "9 の代の本体 (vs_3_0 までと、関数の断片) の逆アセンブル",
        StrangeProgram = "外のメモリを指すか、長すぎる倍精度の即値を持つ本体 (Windows は確かめずに隣のメモリを読むか落ちる) か、9 の代の本体・クラスの継ぎ・デバッグの情報・関数の集まりを持つ入れ物の逆アセンブル",
        WrappedChunk = "大きさが 32 ビットであふれる区画の中身を写す (Windows は読めない所か書けない所まで写し続ける)",
        EndlessMacro = "終わらないか、答えがメモリに収まらないマクロの展開の前処理 (Windows は止まらないか、メモリを使い切る)",
        DeepMacro = "4096 より深く重なったマクロの引数の前処理 (Windows はスタックを使い切って落ちる)",
        DeepDirective = "32 より深く重なった、引数の中の #if の前処理 (Windows はスタックを使い切って落ちる)",
        RedefinedCall = "引数を集めている途中のマクロを、その引数の中で変える前処理 (Windows は放したメモリを読む)",
        TornString = "終わりの引用符の無いままソースの終わりに着く文字列の前処理 (Windows はソースの後ろのバイトを読む)",
        UnreadableInclude = "ID3DInclude の Open が答えた、読めない中身の取り込み",
    }
}
