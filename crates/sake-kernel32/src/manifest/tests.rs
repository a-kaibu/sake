use sake::win::kernel32::manifest::CommonControls;
use crate::manifest::wanted;

/// 名前と版は同じ要素のもので、版 6 だけを求めると答え、他の版は測っていない形にする。
#[test]
fn manifests_name_the_common_controls() {
    const NONE: CommonControls = CommonControls { version6: false, measured: true };
    const SIX: CommonControls = CommonControls { version6: true, measured: true };
    const OTHER: CommonControls = CommonControls { version6: false, measured: false };
    let tag = |attributes: &str| format!("<assembly><assemblyIdentity version=\"1.0.0.0\" name=\"App\"/><dependentAssembly><assemblyIdentity {attributes}/></dependentAssembly></assembly>");
    for (attributes, expected) in [
        ("type=\"win32\" name=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"", SIX),
        ("version = '6.0.0.0' name = 'microsoft.windows.common-controls'", SIX),
        ("name=\"Microsoft.Windows.Common-Controls\" version=\"5.82.0.0\"", OTHER),
        ("typename=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\"", NONE),
        ("name=\"Microsoft.Windows.GdiPlus\" version=\"6.0.0.0\"", NONE),
    ] {
        assert_eq!(wanted(&tag(attributes)), expected, "{attributes}");
    }
    assert_eq!(wanted("<assemblyIdentity name=\"Microsoft.Windows.Common-Controls\"/><assemblyIdentity version=\"6.0.0.0\"/>"), OTHER);
    assert_eq!(wanted("<assemblyIdentity version=\"6.0.0.0\" name=\"Setup\"/><assemblyIdentity name=\"Microsoft.Windows.Common-Controls\" version=\"5.82.0.0\"/>"), OTHER);
    assert_eq!(wanted("<assembly></assembly>"), NONE);
    assert_eq!(wanted(""), NONE);
}
