/* 形式だけの記述で作れる面の、IDirectDraw の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistable1", 3, 0, 5);
    ExitProcess(42);
}
