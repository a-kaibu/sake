/* 向きを変えた写しを持つ源の上の大きさの変換の、初期化の失敗 (CI の windows-2025 で測った)。 */
#include "wicshrunk.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source2_table;
    transform.table = transform_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    fresh(F_BGR24, 0); init("zerow", F_BGR24, 0, 8, 0);
    fresh(F_BGR24, 0); init("zeroh", F_BGR24, 5, 0, 0);
    fresh(F_BGR24, 0); init("badmode", F_BGR24, 5, 8, 9);
    fresh(F_BGR24, 1); init("badmode_direct", F_BGR24, 7, 10, 9);
    fresh(F_BGR24, 0); init("huge", F_BGR24, 0x40000000u, 8, 0);
    fresh(F_BGR24, 0); csize_fail = ODD; init("csizefail", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_fail = 1; init("csizefalse", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_over_w = 5; csize_over_h = 19; init("csizehalf", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_over_w = 26; csize_over_h = 38; init("csizebig", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_over_w = 3; csize_over_h = 4; init("csizesmall", F_BGR24, 5, 8, 0);
    RELEASE(wic);
    ExitProcess(42);
}
