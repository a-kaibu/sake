/* 能力と大きさだけの記述で作れる面の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistkind", 9, 17);
    ExitProcess(42);
}
