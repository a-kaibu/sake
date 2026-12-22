/* プロセスで初めの特別なフォルダーの問い合わせ: 版の情報の問い合わせの後の SHGetSpecialFolderPathA (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

IMPORT DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR name, DWORD *handle);

static void calls(void) {
    DWORD handle;
    GetFileVersionInfoSizeA("sake-missing.exe", &handle);
    SetLastError(1234u);
    special();
    special();
    local_low();
}
