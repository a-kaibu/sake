/* プロセスで初めの特別なフォルダーの問い合わせ: mpr の関数を後で呼ぶ実行ファイルの SHGetSpecialFolderPathA (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

IMPORT DWORD WINAPI WNetGetUniversalNameA(LPCSTR path, DWORD level, void *buffer, DWORD *size);

static void calls(void) {
    DWORD size = sizeof buffer;
    special();
    special();
    WNetGetUniversalNameA("C:\\Windows", 1, buffer, &size);
    SetLastError(1234u);
    local_low();
}
