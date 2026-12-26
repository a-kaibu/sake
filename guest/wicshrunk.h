/* 向きを変えた写し (IWICBitmapSourceTransform) を持つ源の上の大きさの変換の測定の共通部分。 */
#include "wicturned.h"

__attribute__((unused)) static void fresh(DWORD format, DWORD shrinks) {
    start(format);
    can_turn = 0xffffffffu;
    shrink = shrinks;
    csize_fail = 0;
    csize_over_w = 0;
    csize_over_h = 0;
    other_format = 0;
    copy_answer = 0;
    supports_answer = 0;
}

__attribute__((unused)) static void init(const char *name, DWORD format, DWORD w, DWORD h, DWORD mode) {
    void *made = NULL;
    UINT a = 0, b = 0;
    GUID got;
    static const WICRECT part = {1, 1, 2, 2};
    put(name); said("fmt", format); said("w", w); said("h", h); said("mode", mode);
    CALL1(wic, NEW_SCALER, &made);
    told("in", CALL4(made, 8, &source, w, h, mode));
    said("refs", refs);
    ended();
    fail_at = NEVER; csize_fail = 0; supports_answer = 0; copy_answer = 0;
    put("  got");
    told("size", CALL2(made, GET_SIZE, &a, &b)); said("w", a); said("h", b);
    /* 断った後の形式は、初めから持つ値が決まらないので聞かない。 */
    if (a != 0) {
        told("format", CALL1(made, 4, &got)); put(" "); put_format(&got);
    }
    ended();
    copied(made, &part, 100, 4096);
    put("  again"); told("in", CALL4(made, 8, &source, w, h, mode)); said("refs", refs); ended();
    RELEASE(made);
    put(" freed"); said("refs", refs); ended();
}

__attribute__((unused)) static void midway(const char *name, DWORD format, DWORD w, DWORD h, DWORD at_row, DWORD copies) {
    void *made = NULL;
    static const WICRECT all = {0, 0, 5, 8};
    put(name); said("fmt", format); said("row", at_row);
    CALL1(wic, NEW_SCALER, &made);
    told("in", CALL4(made, 8, &source, w, h, 1));
    ended();
    copy_answer = ODD;
    csize_over_h = 0;
    skipped = 0;
    put("  one");
    fail_at = NEVER;
    if (copies) { fail_at = FORMATTED; skipped = at_row; }
    copied(made, &all, 100, 4096);
    fail_at = NEVER; copy_answer = 0;
    put("  two");
    copied(made, &all, 100, 4096);
    RELEASE(made);
}

