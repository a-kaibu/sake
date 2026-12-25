/* 能力と大きさだけの記述で作れる面の、IDirectDraw7 の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistkind", 0, 9, 17);
    ExitProcess(42);
}
