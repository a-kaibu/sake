# shlwapi の測った規則

## SHAutoComplete (guest/comboedit.golden、808、2026-12-20)

- COM を初期化していないスレッドで、ダイアログの ComboBox の中の Edit に SHAutoComplete(Edit, SHACF_FILESYS_ONLY) を呼ぶと E_OUTOFMEMORY (0x8007000E) を返し、最後のエラーを 298 (ERROR_TOO_MANY_POSTS) にする (二度の実行で同じ)。
- ダイアログの手続きには何も送らず、Edit の手続き (GWL_WNDPROC) は替えない。browseui・ieframe・shdocvw・propsys・windows.storage・oleaut32・clbcatq は読み込まれない。

## export の名前 (guest/exports.golden、808、2026-12-20)

- shlwapi.dll は関数 0x39E、名前 0x17C (380 個)。SHAutoComplete は名前で export する。
