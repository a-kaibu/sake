/* PNG・JPEG・GIF のうち png から始める、メタデータの読み手の一歩ごとの測定 (wicstep.h)。 */
#include "wicstep.h"

void entry(void) {
    stepped(0, sizeof files / sizeof *files + 1);
}
