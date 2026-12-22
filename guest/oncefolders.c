/* プロセスで初めの特別なフォルダーの問い合わせ: SHGetSpecialFolderPathA の文書 (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void personal(void) {
    answer("special.personal", (DWORD)SHGetSpecialFolderPathA(NULL, (char *)buffer, 5, FALSE));
}

static void calls(void) {
    personal();
    special();
    personal();
    local_low();
}
