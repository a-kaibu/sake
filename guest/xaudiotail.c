/* guest/xaudiotone.c の続きの場面を順に鳴らすゲスト。 */
#include "xaudiotone.h"

void entry(void) {
    play_scenes("xaudiotail", HEAD_SCENES, SCENES);
    ExitProcess(42);
}
