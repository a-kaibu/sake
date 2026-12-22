/* PNG・JPEG・GIF のうち png から始める、メタデータの読み手の一歩ごとの測定 (wicstep.h)。 */
#include "wicstep.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    stepped(0, sizeof files / sizeof *files + 1);
}
