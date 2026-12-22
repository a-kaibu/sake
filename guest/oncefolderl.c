/* プロセスで初めの特別なフォルダーの問い合わせ: SHGetKnownFolderPath の LocalLow (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    local_low();
    documents();
    folder("folder.create", 0x8005);
    folder("folder.personal", 5);
    special();
}
