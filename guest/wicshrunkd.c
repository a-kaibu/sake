/* 向きを変えた写しを持たない源の上の大きさの変換の、源の参照を足し引きする順 (CI の windows-2025 で測った)。 */
#include "wicshrunk.h"

static HRESULT WINAPI my_query3(void *this, const GUID *iid, void **got) {
    return my_query(this, iid, got);
}
static const void *const plain_table[] = {my_query3, my_add2, my_release2, my_size, my_format, my_resolution, my_palette, my_copy};

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source2_table;
    transform.table = transform_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    source.table = plain_table;
    fresh(F_BGR24, 0); init("ok", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); init("zero", F_BGR24, 0, 8, 0);
    fresh(F_BGR24, 0); init("badmode", F_BGR24, 5, 8, 9);
    fresh(F_BGR24, 0); init("huge", F_BGR24, 0x40000000u, 8, 0);
    fresh(F_BGR24, 0); fail_at = FORMATTED; skipped = 1; init("fmt1", F_BGR24, 5, 8, 0);
    fresh(F_BGR24, 0); fail_at = SIZED; init("size0", F_BGR24, 5, 8, 0);
    fresh(F_BGR565, 0); fail_at = SIZED; skipped = 1; init("size1", F_BGR565, 5, 8, 0);
    fresh(F_IDX8, 0); fail_at = COLORED; init("pal", F_IDX8, 5, 8, 0);
    RELEASE(wic);
    ExitProcess(42);
}
