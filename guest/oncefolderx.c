/* プロセスで初めの特別なフォルダーの問い合わせ: 版の資源の無い自分の実行ファイルの版の問い合わせの後の SHGetSpecialFolderPathA (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR name, DWORD *handle);

static void calls(void) {
    DWORD handle;
    GetModuleFileNameA(NULL, (char *)buffer, sizeof buffer);
    SetLastError(1234u);
    answer("version.size", GetFileVersionInfoSizeA((char *)buffer, &handle));
    special();
    special();
    local_low();
}
