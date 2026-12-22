/* プロセスで初めの特別なフォルダーの問い合わせ: SHGetKnownFolderPath の文書 (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    documents();
    documents();
    local_low();
    local_low();
    folder("folder.personal", 5);
    special();
}
