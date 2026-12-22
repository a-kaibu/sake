/* PNG・JPEG・GIF のうち jpeg から始める、メタデータの読み手の一歩ごとの測定 (wicstep.h)。 */
#include "wicstep.h"

void entry(void) {
    stepped(1, sizeof files / sizeof *files + 1);
}
