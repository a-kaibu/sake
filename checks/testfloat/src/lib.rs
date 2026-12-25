//! Berkeley TestFloat 3e の試験の値を作る道具 testfloat_gen (SoftFloat 3e、8086-SSE の NaN の規則)。

use std::path::{Path, PathBuf};
use std::process::Command;

use sake_guestbuild::run;
use sake_guestbuild::tool::{Pinned, at, made};

const SOFTFLOAT: Pinned = Pinned { url: "https://github.com/ucb-bar/berkeley-softfloat-3", revision: "07ebd29db0cfb55723a79fbbffe99103ef38e305", paths: "/*" };
const TESTFLOAT: Pinned = Pinned { url: "https://github.com/ucb-bar/berkeley-testfloat-3", revision: "a9c849f1b0eb0264b626d9686ffae167d996e3be", paths: "/*" };

/// testfloat_gen の道筋。無ければ、固定した版のソース (BSD、このリポジトリには入れない) を取り寄せて target/testfloat に作る (11 秒)。
pub fn generator() -> Result<PathBuf, String> {
    let target = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target");
    let (place, source) = (target.join("testfloat"), target.join("testfloat-src"));
    let tool = place.join("testfloat_gen");
    made(&place, &[SOFTFLOAT.revision, TESTFLOAT.revision].join(" "), || {
        SOFTFLOAT.fetch(&source.join("softfloat"))?;
        TESTFLOAT.fetch(&source.join("testfloat"))?;
        let make = |name: &str, args: &[&str]| run(Command::new("make").args(["-s", "-j4", "SPECIALIZE_TYPE=8086-SSE", "-C"]).arg(source.join(name).join("build/Linux-x86_64-GCC")).args(args));
        make("softfloat", &["softfloat.a"])?;
        make("testfloat", &["SOFTFLOAT_DIR=../../../softfloat", "testfloat_gen"])?;
        std::fs::copy(source.join("testfloat/build/Linux-x86_64-GCC/testfloat_gen"), &tool).map(drop).map_err(at(&tool))
    })?;
    Ok(tool)
}
