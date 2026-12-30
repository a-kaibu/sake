//! d3dcompiler_47 の関数が止める、扱わない使い方。

sake_core::cases! {
    /// d3dcompiler_47 の、扱わない使い方。
    D3dcompilerCase {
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
        ShaderAssembly = "シェーダーの組み立ての言葉 (asm { … }) を含むソースの翻訳",
        ShaderTarget = "測っていない対象への翻訳 (ps と vs の 4_0・4_1・5_0 の他)",
        ShaderFlags = "D3DCompile の測っていない旗",
        SecondaryData = "D3DCompile2 の、書ける資源を割り当てた容器を相手にする翻訳",
        ResourceValue = "テクスチャや標本の取り方を、構造体・並び・変わる番号で受け渡すソースの翻訳",
        ResourceWrite = "書き込める物 (UAV) を使うソースの翻訳",
        ConstantWrite = "外から値を決める変数を書き換えるソースの翻訳",
        TextureStatus = "テクスチャを読んだ状態か、詳しさの下限を渡すソースの翻訳",
        TextureMethod = "測っていないテクスチャのメソッドを使うソースの翻訳",
        TextureBuffer = "tbuffer を使うソースの翻訳",
        GroupShared = "groupshared の変数を使うソースの翻訳",
        ManyRegisters = "レジスタか容器の大きさの上限を超えるソースの翻訳",
        LargeNumber = "32 ビットに収まらない番号を、意味の名前かレジスタに付けたソースの翻訳",
        LostValue = "値の置き場所を決められなかったソースの翻訳",
        SmallOrLargeNumber = "倍精度の小数か、精度の下限だけを決めた数を使うソースの翻訳",
        RootSignature = "根の署名を書いたソースの翻訳",
        ClipPlanes = "clipplanes を付けた関数の翻訳",
        ShaderIntrinsic = "測っていない組み込み関数を使うソースの翻訳",
        VertexSample = "標本の位置で読み直す関数を、画素でない対象で使うソースの翻訳",
    }
}

impl From<sake_shader::preprocess::Refusal> for D3dcompilerCase {
    fn from(refusal: sake_shader::preprocess::Refusal) -> Self {
        match refusal {
            sake_shader::preprocess::Refusal::DeepDirective => D3dcompilerCase::DeepDirective,
            sake_shader::preprocess::Refusal::DeepMacro => D3dcompilerCase::DeepMacro,
            sake_shader::preprocess::Refusal::EndlessMacro => D3dcompilerCase::EndlessMacro,
            sake_shader::preprocess::Refusal::RedefinedCall => D3dcompilerCase::RedefinedCall,
            sake_shader::preprocess::Refusal::TornString => D3dcompilerCase::TornString,
        }
    }
}

impl From<sake_hlsl::Refusal> for D3dcompilerCase {
    fn from(refusal: sake_hlsl::Refusal) -> Self {
        match refusal {
            sake_hlsl::Refusal::Preprocess(refusal) => Self::from(refusal),
            sake_hlsl::Refusal::ShaderAssembly => Self::ShaderAssembly,
            sake_hlsl::Refusal::ShaderTarget => Self::ShaderTarget,
            sake_hlsl::Refusal::ShaderFlags => Self::ShaderFlags,
            sake_hlsl::Refusal::ResourceValue => Self::ResourceValue,
            sake_hlsl::Refusal::ResourceWrite => Self::ResourceWrite,
            sake_hlsl::Refusal::ConstantWrite => Self::ConstantWrite,
            sake_hlsl::Refusal::TextureStatus => Self::TextureStatus,
            sake_hlsl::Refusal::TextureMethod => Self::TextureMethod,
            sake_hlsl::Refusal::TextureBuffer => Self::TextureBuffer,
            sake_hlsl::Refusal::GroupShared => Self::GroupShared,
            sake_hlsl::Refusal::ManyRegisters => Self::ManyRegisters,
            sake_hlsl::Refusal::LargeNumber => Self::LargeNumber,
            sake_hlsl::Refusal::LostValue => Self::LostValue,
            sake_hlsl::Refusal::SmallOrLargeNumber => Self::SmallOrLargeNumber,
            sake_hlsl::Refusal::RootSignature => Self::RootSignature,
            sake_hlsl::Refusal::ClipPlanes => Self::ClipPlanes,
            sake_hlsl::Refusal::ShaderIntrinsic => Self::ShaderIntrinsic,
            sake_hlsl::Refusal::VertexSample => Self::VertexSample,
        }
    }
}
