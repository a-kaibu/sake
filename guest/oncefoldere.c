/* プロセスで初めの特別なフォルダーの問い合わせ: 作る指定の後の、利用者のものでないフォルダー (`guest/oncefolder.h`)。 */
#include "oncefolder.h"

static void calls(void) {
    folder("folder.common.create", 0x8023);
    folder("folder.common", 0x23);
    folder("folder.windows.create", 0x8024);
    folder("folder.windows", 0x24);
    folder("folder.personal", 5);
}
