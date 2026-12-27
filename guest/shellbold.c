/* "MS Shell Dlg" の 11 と 13 画素の太字の ASCII の字 を一字ずつ書くゲスト。 */
#define FIRST 0x20
#define LAST 0x7E
#define WEIGHT 700
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-11, -13};
    write_glyphs(heights);
    ExitProcess(42);
}
