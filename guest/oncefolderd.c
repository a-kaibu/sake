/* プロセスで初めの特別なフォルダーの問い合わせ: 利用者のものでないフォルダーの二度の問い合わせ (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    folder("folder.common", 0x23);
    folder("folder.common", 0x23);
    folder("folder.windows", 0x24);
    folder("folder.windows", 0x24);
    folder("folder.system", 0x25);
    folder("folder.system", 0x25);
    folder("folder.common", 0x23);
    folder("folder.profile", 0x28);
    folder("folder.local", 0x1C);
    folder("folder.personal", 5);
    local_low();
}
