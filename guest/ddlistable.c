/* 形式だけの記述で作れる面の列挙。 */
#include "ddlistable.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    listable("ddlistable", 0, 5);
    ExitProcess(42);
}
