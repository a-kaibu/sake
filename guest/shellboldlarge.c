/* "MS Shell Dlg" の 16 と 19 画素の太字の ASCII の字 を一字ずつ書くゲスト。 */
#define FIRST 0x20
#define LAST 0x7E
#define WEIGHT 700
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-16, -19};
    write_glyphs(heights);
    ExitProcess(42);
}
