/* "MS Shell Dlg" の 11 と 13 画素の太字の 0x80 以上の字 を一字ずつ書くゲスト。 */
#define FIRST 0x80
#define LAST 0xFF
#define WEIGHT 700
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-11, -13};
    write_glyphs(heights);
    ExitProcess(42);
}
