/*
 * パイプの標準入力と、空白と引用のある引数。渡す中身と引数は guest/guests.toml の stdin と arguments。
 */
#include "stdin.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    read_all();
}
