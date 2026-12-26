/* CMYK の源と、しきい値と種類の組の測定。 */
#include "wicguestcut.h"

void entry(void) {
    DWORD k;
    opened();
    start(F_CMYK);
    one("cmyk fixed", F_IDX8, 0, 0, 3);
    start(F_CMYK);
    one("cmyk bgr24", F_BGR24, 0, 0, 0);
    start(F_CMYK);
    one("cmyk clear", F_IDX8, 0, 0x40490000, 1);
    start(F_CMYK);
    fail_at = RESOLVED;
    one("cmyk resolution fails", F_IDX8, 0, 0, 1);
    start(F_BGR24);
    one("bgr24 clear", F_IDX8, 0, 0x40490000, 1);
    start(F_IDX4);
    one("idx4 clear", F_IDX8, 0, 0x40490000, 1);
    start(F_BGR24);
    fail_at = RESOLVED;
    one("bgr24 resolution fails", F_IDX8, 0, 0, 1);
    start(F_GRAY8);
    one("kind9", F_IDX8, 0, 0, 40);
    start(F_GRAY8);
    one("bad dither", F_IDX8, 99, 0, 1);
    start(F_GRAY8);
    one("fixed clear", F_IDX8, 0, 0x40490000, 3);
    start(F_GRAY8);
    one("bgr clear", F_BGR24, 0, 0x40490000, 0);
    start(F_GRAY8);
    one("bgr kind9", F_BGR24, 0, 0, 40);
    start(F_CMYK);
    one("cmyk kind9", F_IDX8, 0, 0, 40);
    start(F_CMYK);
    one("cmyk dither", F_IDX8, 99, 0, 1);
    for (k = 1; k < 3; k++) {
        start(F_CMYK);
        fail_at = FORMATTED;
        skipped = k;
        said("cmyk format fails", k);
        one("", F_IDX8, 0, 0, 1);
    }
    start(F_CMYK);
    fail_at = SIZED;
    skipped = 1;
    one("cmyk size fails", F_IDX8, 0, 0, 1);
    start(F_CMYK);
    fail_at = QUERIED;
    answer = 0x80004005u;
    one("cmyk query fails", F_IDX8, 0, 0, 1);
    start(F_CMYK);
    fail_at = COPIED;
    one("cmyk copy fails", F_IDX8, 0, 0, 1);
    start(F_GRAY8);
    fail_at = FORMATTED;
    skipped = 1;
    one("clear extra format fails", F_IDX8, 0, 0x40490000, 1);
    start(F_CMYK);
    one("cmyk to cmyk", F_CMYK, 0, 0, 1);
    RELEASE(wic);
    ExitProcess(42);
}
