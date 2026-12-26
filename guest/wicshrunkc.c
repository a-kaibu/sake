/* 向きを変えた写しを持つ源の上の大きさの変換の、初期化の失敗と写しの失敗 (CI の windows-2025 で測った)。 */
#include "wicshrunk.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source2_table;
    transform.table = transform_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    fresh(F_BGR24, 0); csize_over_w = 0; csize_over_h = 4; init("csizezero", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); fail_at = FORMATTED; init("fmt0", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); fail_at = FORMATTED; skipped = 1; init("fmt1", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); fail_at = FORMATTED; skipped = 2; init("fmt2", F_BGR24, 5, 8, 0);
    fresh(F_BGR565, 0); fail_at = FORMATTED; skipped = 3; init("fmt3", F_BGR565, 5, 8, 0);
    fresh(F_BGR24, 1); fail_at = FORMATTED; init("fmt0direct", F_BGR24, 7, 10, 0);
    fresh(F_IDX8, 0); init("index", F_IDX8, 5, 8, 0);
    fresh(F_IDX8, 1); init("index_direct", F_IDX8, 7, 10, 0);
    fresh(F_BGR24, 0); other_format = 1; init("otherfmt", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); can_turn = 0; init("nosupport", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 1); midway("copyfail", F_BGR24, 7, 10, 0, 0);
    fresh(F_BGR24, 0); midway("rowfail0", F_BGR24, 5, 8, 0, 1);
    fresh(F_BGR24, 0); midway("rowfail2", F_BGR24, 5, 8, 2, 1);
    fresh(F_BGR24, 0); csize_over_w = 5; csize_over_h = 8; init("direct_down", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_over_w = 0x40000000u; csize_over_h = 8; init("direct_huge", F_BGR24, 0x40000000u, 8, 0);
    fresh(F_BGR24, 0); csize_over_w = 5; csize_over_h = 0; init("direct_zero", F_BGR24, 5, 0, 0);
    fresh(F_BGR24, 0); csize_over_w = 13; csize_over_h = 8; init("onedim", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_fail = ODD; fail_at = SIZED; init("fallsize", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); csize_fail = ODD; init("fallbad", F_BGR24, 5, 8, 9);
    fresh(F_BGR24, 0); csize_fail = ODD; init("fallzero", F_BGR24, 0, 8, 0);
    RELEASE(wic);
    ExitProcess(42);
}
