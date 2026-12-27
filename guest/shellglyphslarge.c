/* "MS Shell Dlg" の 16 と 19 画素の ASCII の字を一字ずつ書くゲスト。 */
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-16, -19};
    write_glyphs(heights);
    ExitProcess(42);
}
