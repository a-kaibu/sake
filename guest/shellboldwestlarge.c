/* "MS Shell Dlg" の 16 と 19 画素の太字の 0x80 以上の字 を一字ずつ書くゲスト。 */
#define FIRST 0x80
#define LAST 0xFF
#define WEIGHT 700
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-16, -19};
    write_glyphs(heights);
    ExitProcess(42);
}
