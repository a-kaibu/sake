/* プロセスで初めの特別なフォルダーの問い合わせ: version と mpr を取り込む実行ファイルの SHGetSpecialFolderPathA (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

IMPORT DWORD WINAPI WNetGetUniversalNameA(LPCSTR path, DWORD level, void *buffer, DWORD *size);
IMPORT DWORD WINAPI GetFileVersionInfoSizeA(LPCSTR name, DWORD *handle);

static void calls(void) {
    DWORD size = sizeof buffer;
    DWORD handle;
    special();
    special();
    WNetGetUniversalNameA("C:\\Windows", 1, buffer, &size);
    GetFileVersionInfoSizeA("sake-missing.exe", &handle);
    SetLastError(1234u);
    local_low();
}
