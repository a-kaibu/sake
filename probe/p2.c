#include "d3dcompiler.h"
#include "sehseen.h"
#define MANY(x) (sizeof(x) / sizeof((x)[0]))
static void *blob;
static Registration frame;
static int __cdecl handler(ExceptionRecord *r, Registration *f, Context *c, void *d) {
    (void)c; (void)d;
    if (r->flags & 6) return CONTINUE_SEARCH;
    field(" raised=", r->code);
    field(" kind=", r->info[0]);
    unwind_to(f, r, 0);
    resume_at(f);
}
static const void *g_data; static DWORD g_size, g_part, g_flags; static const void *g_content; static DWORD g_content_size; static void **g_out;
static int g_kind; static DWORD g_result;
static void body(void) {
    switch (g_kind) {
    case 0: g_result = D3DGetBlobPart(g_data, g_size, g_part, g_flags, g_out); break;
    case 1: g_result = D3DStripShader(g_data, g_size, g_flags, g_out); break;
    case 2: g_result = D3DSetBlobPart(g_data, g_size, g_part, g_flags, g_content, g_content_size, g_out); break;
    case 3: g_result = D3DGetInputSignatureBlob(g_data, g_size, g_out); break;
    case 4: g_result = D3DGetOutputSignatureBlob(g_data, g_size, g_out); break;
    case 5: g_result = D3DGetInputAndOutputSignatureBlob(g_data, g_size, g_out); break;
    case 6: g_result = D3DGetDebugInfo(g_data, g_size, g_out); break;
    case 7: g_result = D3DCreateBlob(g_size, g_out); break;
    }
}
static void go(const char *name, int kind, const void *data, DWORD size, DWORD part, DWORD flags) {
    g_kind = kind; g_data = data; g_size = size; g_part = part; g_flags = flags;
    blob = KEPT;
    text(name);
    SetLastError(1234);
    if (attempt(&frame, handler, body)) { end_row(); return; }
    show_answer(g_result, blob);
}
static const char *const NAMES[] = {"get", "strip", "set", "in", "out", "inout", "debug", "create"};
static void three(const char *name, const void *data, DWORD size) {
    int k;
    for (k = 0; k < 3; k++) { text(name); text(" "); text(NAMES[k]); go("", k, data, size, k == 2 ? 10 : 0, 0); }
}
static void put_size(DWORD at, DWORD value) { int i; for (i = 0; i < 4; i++) ((unsigned char *)box)[at + i] = (unsigned char)(value >> 8 * i); }
void entry(void) {
    DWORD i, k, size;
    static unsigned char odd[4096];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    g_out = &blob; g_content = "abcdefghijkl"; g_content_size = 4;
    /* 最後の区画の大きさ × 前の区画の端数 */
    for (k = 0; k < 4; k++) {
        static const char *const FIRST[] = {"ISGN4 SHDR", "ISGN1 SHDR", "ISGN2 SHDR", "ISGN3 SHDR"};
        static const DWORD AT[] = {0x28 + 12, 0x28 + 9, 0x28 + 10, 0x28 + 11};
        for (i = 0; i < 20; i++) {
            size = build(FIRST[k]); put_size(AT[k] + 4, i); seal(box);
            field("first ", k); field(" last size ", i); go(" get", 0, box, size, 1, 0);
            field("first ", k); field(" last size ", i); go(" strip", 1, box, size, 0, 0);
        }
    }
    /* 番地の端数 */
    for (k = 0; k < 4; k++) for (i = 0; i < 14; i++) {
        size = build("ISGN SHDR"); put_size(0x3c, i); seal(box);
        { DWORD j; for (j = 0; j < size + 16; j++) odd[j + k] = ((unsigned char *)box)[j]; }
        field("base ", k); field(" last size ", i); go(" strip", 1, odd + k, size, 0, 0);
    }
    /* 前の区画の大きさに端数があるとき、次の区画はどこなら受けるか */
    for (k = 0; k < 6; k++) for (i = 0; i < 9; i++) {
        size = build("ISGN16 SHDR"); put_size(0x2c, k); box[9] = 0x30 + i;
        { unsigned char *b = (unsigned char *)box + 0x30 + i; b[0] = 'S'; b[1] = 'H'; b[2] = 'D'; b[3] = 'R'; b[4] = 4; b[5] = b[6] = b[7] = 0; }
        seal(box); field("first size ", k); field(" second at ", 0x30 + i); go("", 1, box, size, 0, 0);
    }
    /* 一つ目の位置 */
    for (i = 0; i < 12; i++) { size = build("ISGN16"); box[8] = 0x1c + i * 4; { unsigned char *b = (unsigned char *)box + 0x1c + i * 4; if (i > 2) { b[0] = 'S'; b[1] = 'H'; b[2] = 'D'; b[3] = 'R'; b[4] = 4; b[5] = b[6] = b[7] = 0; } } seal(box); field("only at ", 0x1c + i * 4); go("", 1, box, size, 0, 0); }
    size = build("ISGN16"); box[8] = 0x23; seal(box); go("only at 23", 1, box, size, 0, 0);
    size = build("ISGN16"); box[8] = 0x25; seal(box); go("only at 25", 1, box, size, 0, 0);
    /* 頭より短い・数が合わない */
    for (i = 0; i < 0x28; i++) { build(""); box[6] = i; field("small ", i); go(" get", 0, box, i, 0, 0); field("small ", i); go(" strip", 1, box, i, 0, 0); }
    for (i = 0; i < 0x28; i++) { build("ISGN8"); box[6] = i; box[7] = 0; if (i >= 32) seal(box); field("none ", i); go(" strip", 1, box, i, 0, 0); }
    /* 検査和だけが違う */
    for (k = 1; k < 5; k++) { size = build("ISGN SHDR SDBG OSGN"); box[k] ^= 1; field("sum ", k); three("", box, size); for (i = 3; i < 7; i++) { field("sum ", k); text(" "); go(NAMES[i], (int)i, box, size, 0, 0); } }
    size = build("ISGN SHDR"); for (i = 1; i < 5; i++) box[i] = 0; three("sum zero", box, size);
    go("sum zero part 7fff", 0, box, size, 0x7fff, 0); go("sum zero flags 1", 0, box, size, 0, 1); go("sum zero part 1", 0, box, size, 1, 0);
    go("sum zero set part 0", 2, box, size, 0, 0); go("sum zero set flags 1", 2, box, size, 10, 1);
    { g_content_size = 0; go("sum zero set none", 2, box, size, 10, 0); g_content_size = 4; }
    for (i = 0; i < 32; i++) { static const DWORD P[] = {0, 10, 12}; size = build("ISGN PRIV ILDN PRIV2 ILDN3"); field("set part ", P[i % 3]); if (i < 3) go("", 2, box, size, P[i], 0); }
    for (i = 3; i < 7; i++) { size = build("SHDR"); text("missing "); go(NAMES[i], (int)i, box, size, 0, 0); size = build("ISGN"); text("half "); go(NAMES[i], (int)i, box, size, 0, 0); size = build("OSGN"); text("other half "); go(NAMES[i], (int)i, box, size, 0, 0); size = build("ISGN PCSG"); text("in patch "); go(NAMES[i], (int)i, box, size, 0, 0); }
    size = build("OSGN PCSG"); go("part 4 osgn pcsg", 0, box, size, 4, 0); size = build("OSGN ISGN"); go("part 4 osgn isgn", 0, box, size, 4, 0); go("part 2 osgn isgn", 0, box, size, 2, 0);
    size = build("PCSG"); go("part 4 pcsg", 0, box, size, 4, 0);
    size = build("PCSG OSGN ISGN"); go("part 4 pcsg osgn isgn", 0, box, size, 4, 0);
    size = build("ISGN SHDR");
    { static const DWORD LEN[] = {5, 63, 64, 100, 200}; static unsigned char content[256]; for (i = 0; i < 256; i++) content[i] = (unsigned char)i; g_content = content; for (i = 0; i < 5; i++) { g_content_size = LEN[i]; field("set long ", LEN[i]); go("", 2, box, size, 10, 0); } g_content_size = 4; }
    /* NULL */
    for (i = 0; i < 8; i++) { DWORD part = i == 2 ? 10 : 0; text(NAMES[i]); go(" null data", (int)i, i == 7 ? box : NULL, size, part, 0); text(NAMES[i]); go(" null data size 0", (int)i, NULL, 0, part, 0); }
    g_out = NULL;
    for (i = 0; i < 8; i++) { DWORD part = i == 2 ? 10 : 0; text(NAMES[i]); go(" null out", (int)i, box, size, part, 0); text(NAMES[i]); go(" null out, bad size", (int)i, box, 3, part, 0); text(NAMES[i]); go(" null out, null data", (int)i, NULL, 3, part, 0); }
    g_out = (void **)8;
    for (i = 0; i < 8; i++) { DWORD part = i == 2 ? 10 : 0; text(NAMES[i]); go(" bad out", (int)i, box, size, part, 0); }
    g_out = &blob;
    for (i = 0; i < 7; i++) { DWORD part = i == 2 ? 10 : 0; text(NAMES[i]); go(" bad data", (int)i, (void *)8, size, part, 0); }
    text("set"); g_content = (void *)8; go(" bad content", 2, box, size, 10, 0); g_content = "abcd";
    for (i = 0; i < 4; i++) { size = build("ISGN SHDR"); text(NAMES[i]); go(" total over", (int)i, box, 0x7fffff00, i == 2 ? 10 : 0, 0); }
    put("p2: far\r\n");
    { static const DWORD N[] = {0x80000000u, 0xfffff000u, 0xffffffe0u, 0xfffffff0u, 0xfffffff8u, 0xfffffffcu, 0xffffffffu};
      for (i = 0; i < 7; i++) { size = build("ISGN SHDR"); put_size(0x3c, N[i]); seal(box); field("far ", N[i]); go(" get", 0, box, size, 0, 0); }
      for (i = 0; i < 7; i++) { size = build("ISGN SHDR"); put_size(0x2c, N[i]); seal(box); field("far first ", N[i]); go(" get", 0, box, size, 0, 0); }
    }
    put("p2: end\r\n");
    size = build("ISGN SHDR"); put_size(0x3c, 0xfffffff8u); seal(box); go("far strip", 1, box, size, 0, 0);
    put("p2: last\r\n");
    ExitProcess(42);
}
