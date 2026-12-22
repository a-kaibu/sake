/* プロセスで初めの特別なフォルダーの問い合わせ: SHGetFolderPathW の文書 (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    folder("folder.personal", 5);
    folder("folder.personal", 5);
    local_low();
    local_low();
    documents();
    special();
}
