/* プロセスで初めの特別なフォルダーの問い合わせ: SHGetFolderPathW の作る指定の文書 (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    folder("folder.create", 0x8005);
    folder("folder.create", 0x8005);
    folder("folder.personal", 5);
    local_low();
    local_low();
}
