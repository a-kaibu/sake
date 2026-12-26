/* 源の呼び出しを一つずつ失敗させたときの、答えと残る参照。 */
#include "wicguestcut.h"

void entry(void) {
    DWORD k;
    opened();
    for (k = 0; k < 6; k++) {
        start(F_GRAY8);
        fail_at = FORMATTED;
        skipped = k;
        said("format fails", k);
        one("", F_IDX8, 0, 0, 1);
    }
    for (k = 0; k < 2; k++) {
        start(F_GRAY8);
        fail_at = SIZED;
        skipped = k;
        said("size fails", k);
        one("", F_IDX8, 0, 0, 1);
    }
    start(F_GRAY8);
    fail_at = RESOLVED;
    one("resolution fails", F_IDX8, 0, 0, 1);
    start(F_GRAY8);
    fail_at = QUERIED;
    answer = 0x80004005u;
    one("query fails", F_IDX8, 0, 0, 1);
    for (k = 0; k < 3; k += 2) {
        start(F_GRAY8);
        fail_at = COPIED;
        copies_left = k;
        said("copy fails", k);
        one("", F_IDX8, 0, 0, 1);
    }
    start(F_IDX4);
    fail_at = COLORED;
    one("colors fail", F_IDX8, 0, 0, 1);
    RELEASE(wic);
    ExitProcess(42);
}
