/* usp10 の描画 (ScriptTextOut と ScriptStringOut) の答えと画素を、文字ごとに幅の違う MS P ゴシックと、太字にした MS UI Gothic の面で読むゲスト。 */
#include "uspdrawall.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    chosen(&FACES[2], drawn);
    chosen(&FACES[3], drawn);
    ExitProcess(42);
}
