/* "MS Shell Dlg" の 11 と 13 画素の ASCII の字を一字ずつ書くゲスト。 */
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-11, -13};
    write_glyphs(heights);
    ExitProcess(42);
}
