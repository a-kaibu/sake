//! 記憶域のファイルの置き方と、名前のつづり。

use super::*;

impl Drives for FakeHost {
    #[inline(never)]
    fn drive(&mut self, leaves: &mut dyn Leaves, program: Program<'_>, options: Options) -> Outcome {
        run_program(leaves, self, &mut Reference, program, options)
    }
}

impl FakeHost {
    /// ファイルを置く。道筋は `/` で区切る。
    ///
    /// # 契約
    /// - 後: `/` で区切った道筋の、大文字と小文字の違いを除いた形のファイルの内容を `contents` にする (あれば置き換える) @test(the_fake_host_follows_the_model)
    #[flux_rs::spec(fn(&mut Self, &str, &[u8]) -> ())]
    pub fn add_file(&mut self, path: &str, contents: &[u8]) {
        self.spell(&spelled_path(path));
        self.files.put(spelled_path(path).folded().into_path(), contents.to_vec());
    }

    /// 記憶域の中身が同じで、他は新しい、`behavior` の振る舞いのホスト (別の機械へ記憶域だけを移した形)。
    ///
    /// # 契約
    /// - 後: 記憶域は `self` と同じで、開いたファイル・要求・出力・入力は無く、時刻は 0 @test(sake::saves a_program_goes_on_in_another_host)
    #[must_use]
    pub fn moved(&self, behavior: Behavior) -> FakeHost {
        FakeHost { files: self.files.clone(), directories: self.directories.clone(), spelled: self.spelled.clone(), ..FakeHost::new(behavior) }
    }

    /// 道筋 `path` の各々の段の綴りを、まだ覚えていなければ覚える。
    ///
    /// # 契約
    /// - 後: `path` の各々の前の部分の畳んだ形から、その最後の名前の綴りへ (既にあれば変えない) @test(listings_agree_between_the_native_and_fake_hosts)
    pub(super) fn spell(&mut self, path: &HostPath) {
        let mut prefix = Vec::with_capacity(path.parts().len());
        for part in path.parts() {
            prefix.push(part.clone());
            self.spelled.entry(HostPath::new(prefix.clone()).folded().into_path()).or_insert_with(|| part.clone());
        }
    }

    /// ファイルの内容。
    ///
    /// # 契約
    /// - 拒む: その道筋のファイルが無ければ `None` @test(the_fake_host_follows_the_model)
    /// - 後: 大文字と小文字を区別せずに探したファイルの内容 @test(the_fake_host_follows_the_model)
    #[must_use]
    pub fn file(&self, path: &str) -> Option<&[u8]> {
        self.files.get(&spelled_path(path).folded().into_path()).map(Vec::as_slice)
    }
}

/// `/` で区切った道筋の、大文字と小文字の違いを除いた形 (空の部分は飛ばす)。
///
/// # 契約
/// - 後: `/` で区切った空でない部分を、綴りを変えずに順に並べた道筋 @test(listings_agree_between_the_native_and_fake_hosts)
fn spelled_path(path: &str) -> HostPath {
    // 閉包で選ぶ繰り返し (`filter`) は Flux が扱えないので、`for` で集める。
    let mut parts = Vec::new();
    for part in path.split('/') {
        if !part.is_empty() {
            parts.push(Wtf8::from(part));
        }
    }
    HostPath::new(parts)
}
