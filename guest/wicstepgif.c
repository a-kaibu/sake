/* PNG・JPEG・GIF のうち gif から始める、メタデータの読み手の一歩ごとの測定 (wicstep.h)。 */
#include "wicstep.h"

void entry(void) {
    stepped(2, sizeof files / sizeof *files + 1);
}
