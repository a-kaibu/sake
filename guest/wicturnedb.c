/* 向きを変えた写しを持つ源の上の向きの変換の、向きの指定の語と、画素を読む道に移るときの測定 (CI の windows-2025 で測った)。 */
#include "wicturned.h"

void entry(void) {
    static const DWORD turns[] = {2, 3, 8, 16, 9, 11, 24, 4, 0x101, 0xffffffffu};
    static const WICRECT part = {1, 2, 3, 2};
    DWORD k;
    void *made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source2_table;
    transform.table = transform_table;
    wic = factory();
    wide = WIDE;
    high = HIGH;
    for (k = 0; k < sizeof turns / sizeof turns[0]; k++) {
        start(F_BGR24);
        can_turn = 0xffffffffu;
        put("opt"); said("turn", turns[k]);
        made = opened(turns[k]);
        tried(made, "part", &part, 100, 4096, pixels);
        closed(made);
    }
    for (k = 0; k < 2; k++) {
        start(F_BGR24);
        can_turn = 0;
        fail_at = FORMATTED;
        put("fallfmt"); said("turn", k);
        made = opened(k);
        fail_at = NEVER;
        closed(made);
        start(F_BGR24);
        can_turn = 0;
        put("fallok"); said("turn", k);
        made = opened(k);
        tried(made, "after", &part, 100, 4096, pixels);
        closed(made);
    }
    RELEASE(wic);
    ExitProcess(42);
}
