/* ScriptStringOut が重なる字の濃さをどの切れ端の間で足し合わせるかを、メモリのフォントの面で読むゲスト。 */
#include "uspgroupall.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    readied();
    chosen(&FACES[0], drawn);
    ExitProcess(42);
}
