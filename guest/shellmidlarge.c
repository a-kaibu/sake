/* "Microsoft Sans Serif" の 15 と 18 画素の ASCII の字を一字ずつ書くゲスト。 */
#define FIRST 0x20
#define LAST 0x7E
#define WEIGHT 400
#define FACE "Microsoft Sans Serif"
#include "shellglyphs.h"

void entry(void) {
    static const int heights[] = {-15, -18};
    write_glyphs(heights);
    ExitProcess(42);
}
