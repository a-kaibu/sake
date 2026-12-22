/* 能力と形式の記述で作れる面の、IDirectDraw7 の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistcaps", 0, 5, 9);
    ExitProcess(42);
}
