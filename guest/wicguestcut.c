/* 源の形式・変換の先・しきい値ごとの、源への要求の順と選んだ色と画素。 */
#include "wicguestcut.h"

void entry(void) {
    static const DWORD from[] = {F_GRAY8, F_BGR24, F_BGRA, F_IDX4, F_CMYK, F_BGR565};
    DWORD i;
    opened();
    for (i = 0; i < 6; i++) {
        start(from[i]);
        put(formats[from[i]].name);
        one(" idx8", F_IDX8, 0, 0, 1);
    }
    for (i = 0; i < 2; i++) {
        start(i ? F_GRAY8 : F_BGRA);
        one("idx4 clear", F_IDX4, 0, 0x40490000, 1);
        start(i ? F_GRAY8 : F_BGRA);
        one("bw cut", F_BW, 0, 0, 1);
        start(i ? F_GRAY8 : F_BGRA);
        one("idx1 diffused", F_IDX8 - 3, 8, 0, 1);
    }
    RELEASE(wic);
    ExitProcess(42);
}
