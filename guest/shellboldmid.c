/* "Microsoft Sans Serif" の 12 と 14 画素の太字の ASCII の字 を一字ずつ書くゲスト。 */
#define FIRST 0x20
#define LAST 0x7E
#define WEIGHT 700
#define FACE "Microsoft Sans Serif"
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-12, -14};
    write_glyphs(heights);
    ExitProcess(42);
}
