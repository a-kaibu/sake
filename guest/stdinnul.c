/*
 * 標準入力を渡されない (NUL を渡された) ときの読み方。
 */
#include "stdin.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    read_all();
}
