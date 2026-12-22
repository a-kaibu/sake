/* 能力と形式の記述で作れる面の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistcaps", 5, 9);
    ExitProcess(42);
}
