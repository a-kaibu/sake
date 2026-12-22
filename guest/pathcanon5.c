/*
 * パスの `.` と `..` を畳む縦断シナリオの続き (shlwapi の PathCanonicalizeW): 5 つの字 (`a` `\` `/` `:` `.`) を長さ 5 に並べた
 * 全ての文字列 (3125 個)。行の形は `guest/pathcanon.c` と同じ。
 */
#include "pathfold.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    str("pathcanon5: start\r\n");
    strings(5);
    str("pathcanon5: exit\r\n");
    flush();
    ExitProcess(42);
}
