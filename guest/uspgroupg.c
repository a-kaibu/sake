/* ScriptStringOut が重なる字の濃さをどの切れ端の間で足し合わせるかを、MS ゴシックの面で、前の半分の文字列について読むゲスト。 */
#define TEXTS_TO 6
#include "uspgroupall.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    chosen(&FACES[1], drawn);
    ExitProcess(42);
}
