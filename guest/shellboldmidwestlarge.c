/* "Microsoft Sans Serif" の 15 と 18 画素の太字の 0x80 以上の字 を一字ずつ書くゲスト。 */
#define FIRST 0x80
#define LAST 0xFF
#define WEIGHT 700
#define FACE "Microsoft Sans Serif"
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-15, -18};
    write_glyphs(heights);
    ExitProcess(42);
}
