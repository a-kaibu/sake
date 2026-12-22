/* プロセスで初めの特別なフォルダーの問い合わせ: SHGetSpecialFolderPathA (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    special();
    special();
    local_low();
    local_low();
    folder("folder.personal", 5);
}
