/* 能力と形式の記述で作れる面の、IDirectDraw の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistcaps1", 3, 5, 9);
    ExitProcess(42);
}
