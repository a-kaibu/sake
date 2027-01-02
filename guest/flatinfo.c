#include "flatinfo.h"

/* 版 5.82 の差し替えたウィンドウは平らな棒が自分の位置を持つので、性質だけを問う。 */
void entry(void) {
    run("flatinfo", 0);
    ExitProcess(42);
}
