/*
 * 壊れたシェーダーの入れ物 (DXBC) と NULL・読めない引数への d3dcompiler_47.dll の答え: どの語をどの順で確かめるか。
 */
#include "d3dcompiler.h"

IMPORT void *WINAPI VirtualAlloc(void *address, DWORD size, DWORD type, DWORD protect);
IMPORT int WINAPI VirtualProtect(void *address, DWORD size, DWORD protect, DWORD *old);

/* `box` の番地 `at` に 4 バイトの値を書く。 */
static void patch(DWORD at, DWORD value) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        ((unsigned char *)box)[at + i] = (unsigned char)(value >> (8 * i));
    }
}

/* 取り出す・剥がす・置くの三つを、`data` の入れ物に。 */
static void three(const char *name, DWORD value, const void *data, DWORD size) {
    DWORD i;
    for (i = GET; i <= SET; i++) {
        field(name, value);
        text(" ");
        about((enum Call)i, data, size, i == SET ? 10 : 0, 0);
        call(CALL_NAMES[i]);
    }
}

static void one(enum Call which, const char *name, DWORD value, DWORD size) {
    field(name, value);
    about(which, box, size, 0, 0);
    call("");
}

/* 頭の語・長さ・区画の数。 */
static void heads(void) {
    static const DWORD COUNTS[] = {0, 1, 3, 0x3ff00000u, 0x40000000u, 0xffffffffu};
    DWORD i, k, size;
    size = build("ISGN SHDR");
    for (i = 0; i <= size + 4; i++) {
        one(STRIP, "length ", i, i);
    }
    for (i = 0; i < 18; i++) {
        size = build("ISGN SHDR");
        box[i] ^= 1;
        three("word ", i, box, size);
    }
    for (i = 0; i < sizeof COUNTS / sizeof COUNTS[0]; i++) {
        size = build("ISGN SHDR");
        box[7] = COUNTS[i];
        seal(box);
        three("count ", COUNTS[i], box, size);
    }
    /* 区画の無い入れ物と、長さの足りない一つ・二つの区画の入れ物。 */
    for (k = 0; k < 3; k++) {
        static const char *const SHORT[] = {"", "ISGN0", "ISGN0 SHDR0"};
        for (i = 28; i < 60; i++) {
            build(SHORT[k]);
            box[6] = i;
            if (i >= 32) {
                seal(box);
            }
            field("chunks ", k);
            one(STRIP, " total ", i, i);
        }
    }
}

/* 区画の位置と大きさ。 */
static void places(void) {
    static const DWORD LASTS[] = {0x7ffffff0u, 0x80000000u, 0xffffff00u, 0xfffffff0u, 0xfffffff6u, 0xfffffff7u, 0xfffffff8u, 0xfffffff9u, 0xffffffffu};
    DWORD i, k, size;
    for (k = 0; k < 4; k++) {
        static const char *const FIRSTS[] = {"ISGN4 SHDR", "ISGN1 SHDR", "ISGN2 SHDR", "ISGN3 SHDR"};
        static const DWORD LENGTHS[] = {4, 1, 2, 3};
        for (i = 6; i < 14; i++) {
            size = build(FIRSTS[k]);
            patch(0x28 + 8 + LENGTHS[k] + 4, i);
            seal(box);
            field("first ", LENGTHS[k]);
            one(STRIP, " last ", i, size);
        }
    }
    for (k = 0; k < 6; k++) {
        for (i = 0x2f; i < 0x38; i++) {
            size = build("ISGN16 SHDR");
            patch(0x28 + 4, k);
            box[9] = i;
            patch(i, 0x52444853u);
            patch(i + 4, 4);
            seal(box);
            field("first ", k);
            one(STRIP, " second at ", i, size);
        }
    }
    for (i = 0x20; i < 0x2c; i++) {
        size = build("ISGN16");
        box[8] = i;
        if (i > 0x24) {
            patch(i, 0x52444853u);
            patch(i + 4, 4);
        }
        seal(box);
        one(STRIP, "only at ", i, size);
    }
    for (i = 0; i < sizeof LASTS / sizeof LASTS[0]; i++) {
        size = build("ISGN SHDR");
        patch(0x3c, LASTS[i]);
        seal(box);
        one(GET, "last ", LASTS[i], size);
        size = build("ISGN SHDR");
        patch(0x2c, LASTS[i]);
        seal(box);
        one(GET, "first ", LASTS[i], size);
    }
    /* あふれる大きさの最後の区画は、触らない限り害が無い。 */
    size = build("ISGN PRIV");
    patch(0x3c, 0xfffffff8u);
    seal(box);
    about(SET, box, size, 10, 0);
    call("replace the wrapped");
    about(STRIP, box, size, 0, 8);
    call("strip the wrapped");
    size = build("ISGN SHDR");
    patch(0x2c, 0xfffffff0u);
    box[9] = 0x20;
    seal(box);
    one(GET, "back to ", 0x20, size);
}

/* 検査和と引数の確かめの順。 */
static void orders(void) {
    static const DWORD PARTS[] = {0, 1, 10, 0x7fff};
    DWORD i, k, size;
    for (i = 1; i < 5; i++) {
        size = build("ISGN SHDR SDBG OSGN");
        box[i] ^= 0x100;
        for (k = GET; k <= DEBUG; k++) {
            field("sum ", i);
            text(" ");
            about((enum Call)k, box, size, k == SET ? 10 : 0, 0);
            call(CALL_NAMES[k]);
        }
    }
    for (k = 0; k < 4; k++) {
        for (i = 0; i < 2; i++) {
            size = build("ISGN SHDR");
            box[1] ^= 1;
            field("sum, part ", PARTS[k]);
            field(" flags ", i);
            about(GET, box, size, PARTS[k], i);
            call(" get");
            field("sum, part ", PARTS[k]);
            field(" flags ", i);
            about(SET, box, size, PARTS[k], i);
            call(" set");
        }
    }
    about(SET, box, size, 10, 0);
    now.content_size = 0;
    call("sum, no content");
    about(SET, box, size, 10, 0);
    now.content = (const void *)8;
    call("sum, bad content");
}

/* NULL と読めない引数。 */
static void nulls(void) {
    static const char *const DATA[] = {"good", "missing", "broken", "null", "bad", "bad, short"};
    static const char *const BLOBS[] = {"out", "null out", "bad out"};
    DWORD i, k, j, size;
    for (i = GET; i <= DEBUG; i++) {
        for (k = 0; k < 6; k++) {
            for (j = 0; j < 3; j++) {
                size = build(k == 1 ? "SHDR" : "ISGN SHDR SDBG OSGN");
                if (k == 2) {
                    box[5] = 9;
                }
                about((enum Call)i, k == 3 ? NULL : k > 3 ? (const void *)8 : box, k == 5 ? 31 : size, i == SET ? 10 : 0, 0);
                now.blob = j == 0 ? &made : j == 1 ? NULL : (void **)8;
                text(CALL_NAMES[i]);
                text(" ");
                text(DATA[k]);
                text(", ");
                call(BLOBS[j]);
            }
        }
    }
    size = build("ISGN SHDR");
    for (i = 0; i < 3; i++) {
        for (k = 0; k < 2; k++) {
            field("content ", i);
            field(" size ", k * 4);
            about(SET, box, size, 10, 0);
            now.content = i == 0 ? (const void *)"abcd" : i == 1 ? NULL : (const void *)8;
            now.content_size = k * 4;
            call("");
        }
    }
}

/* 読めないページの手前に置いた入れ物: 何をどこまで読むか。 */
static void edges(void) {
    /* 読める長さと、変える語の番地と値。 */
    static const struct {
        DWORD keep;
        DWORD at;
        DWORD value;
    } EDGES[] = {
        {0x48, 0, 0},
        {0x48, 0x3c, 9},
        {0x20, 0, 0},
        {0x20, 0x1c, 0x1000},
        {0x20, 0x1c, 0x40000001},
        {0x24, 0x20, 0x26},
        {0x28, 0, 0},
        {0x28, 0x20, 0x24},
        {0x2c, 0x20, 0x26},
        {0x30, 0x20, 0x26},
        {0x30, 0x2c, 0x100},
        {0x30, 0x24, 0x40},
        {0x40, 0, 0},
        {0x42, 0x24, 0x39},
        {0x40, 0x3c, 0x100},
        {0x40, 0x24, 0x41},
        {0x44, 4, 0},
    };
    unsigned char *page = VirtualAlloc(NULL, 8192, 0x3000, 4);
    DWORD old, i, k, size;
    VirtualProtect(page + 4096, 4096, 1, &old);
    for (k = 0; k < sizeof EDGES / sizeof EDGES[0]; k++) {
        DWORD keep = EDGES[k].keep;
        size = build("ISGN SHDR");
        if (EDGES[k].at != 0) {
            patch(EDGES[k].at, EDGES[k].value);
        }
        if (EDGES[k].at != 4) {
            seal(box);
        }
        for (i = 0; i < keep; i++) {
            page[4096 - keep + i] = ((unsigned char *)box)[i];
        }
        for (i = GET; i <= STRIP; i++) {
            field("edge ", keep);
            field(" at ", EDGES[k].at);
            field(" value ", EDGES[k].value);
            text(" ");
            about((enum Call)i, page + 4096 - keep, size, 0, 0);
            call(CALL_NAMES[i]);
        }
    }
    /* どの端数の番地の入れ物も同じに読む。 */
    size = build("ISGN5 SHDR");
    for (k = 0; k < 4; k++) {
        for (i = 0; i < size; i++) {
            page[k + i] = ((unsigned char *)box)[i];
        }
        three("offset ", k, page + k, size);
    }
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    heads();
    places();
    orders();
    nulls();
    edges();
    ExitProcess(42);
}
