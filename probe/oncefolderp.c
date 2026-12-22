/* プロセスで初めの特別なフォルダーの問い合わせ: 全員のデータ (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    folder("folder.common", 0x23);
    folder("folder.personal", 5);
    folder("folder.common.create", 0x8023);
    folder("folder.windows.create", 0x8024);
    folder("folder.profile.create", 0x8028);
    folder("folder.appdata.create", 0x801A);
    local_low();
    local_low();
}
