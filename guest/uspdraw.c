/* usp10 の描画 (ScriptTextOut と ScriptStringOut) の答えと画素を、メモリのフォントと MS ゴシックの面で読むゲスト。 */
#include "uspdrawall.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    chosen(&FACES[0], drawn);
    chosen(&FACES[1], drawn);
    ExitProcess(42);
}
