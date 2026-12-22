#include "d3dcompiler.h"
#include "sehseen.h"

static const char *const TAGS[] = {"ISGN","ISG1","OSGN","OSG1","OSG5","PCSG","PSG1","SDBG","SPDB","Aon9","XNAP","XNAS","PRIV","RTS0","ILDN","ILDB","SHDR","SHEX","RDEF","STAT","SFI0","IFCE","LIBF","LIBH","LFS0","DXIL","HASH","PSV0","CLI4","FX10","CTAB","isgn"};
#define MANY(x) (sizeof(x) / sizeof((x)[0]))
static const char ALL[] = "RDEF ISGN ISG1 OSGN OSG1 OSG5 PCSG PSG1 SHDR SHEX STAT SFI0 SDBG SPDB Aon9 XNAP XNAS PRIV RTS0 ILDN ILDB";
static const char BACK[] = "ILDB ILDN RTS0 PRIV XNAS XNAP Aon9 SPDB SDBG SFI0 STAT SHEX SHDR PSG1 PCSG OSG5 OSG1 OSGN ISG1 ISGN RDEF";
static const DWORD PARTS[] = {0,1,2,3,4,5,6,7,8,9,10,11,12,13,14,15,16,17,18,19,20,0x7fff,0x8000,0x8001,0x8002,0x8003,0x8004,0x8005,0x8006,0xffffffff};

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
static int g_kind;
static DWORD g_result;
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
    if (g_out != NULL) g_out = &blob;
    text(name);
    SetLastError(1234);
    if (attempt(&frame, handler, body)) { end_row(); return; }
    show_answer(g_result, blob);
}
static void parts(const char *name, const char *tags) {
    DWORD size = build(tags), i;
    text(name); text(" <"); text(tags); text(">"); end_row();
    for (i = 0; i < MANY(PARTS); i++) {
        field("part ", PARTS[i]);
        go("", 0, box, size, PARTS[i], 0);
    }
    go("in", 3, box, size, 0, 0); go("out", 4, box, size, 0, 0); go("inout", 5, box, size, 0, 0); go("debug", 6, box, size, 0, 0);
}
static void malformed(const char *name, DWORD size) {
    field(name, size);
    go(" get", 0, box, size, 0, 0);
    field(name, size);
    go(" strip", 1, box, size, 0, 0);
    field(name, size);
    go(" private", 2, box, size, 10, 0);
}
void entry(void) {
    DWORD i, k, size;
    static unsigned char odd[256];
    static const DWORD unknown[4] = {0, 0, 0x000000C0u, 0x46000000u};
    static const DWORD blob_iid[4] = {0x8BA5FB08u, 0x40E25195u, 0x980D58ACu, 0x02013A9Cu};
    static const DWORD other[4] = {0x12345678u, 0x9ABCDEF0u, 0x11223344u, 0x55667788u};
    static const DWORD SIZES[] = {0, 1, 3, 4, 5, 8, 100, 0x7fffffff, 0x80000000, 0xffffff00, 0xfffffff0, 0xffffffff};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    g_out = &blob;
    put("p1: start\r\n");
    for (i = 0; i < MANY(SIZES); i++) {
        g_kind = 7; g_size = SIZES[i]; blob = KEPT;
        field("create ", SIZES[i]); SetLastError(1234); body();
        field(" ", g_result); field(" error=", GetLastError());
        if (blob != KEPT && blob != NULL) {
            DWORD n = SLOT(COUNT, blob, 4)(blob), nonzero = 0; unsigned char *p = SLOT(POINTER, blob, 3)(blob);
            for (k = 0; k < n && k < 1000; k++) nonzero |= p[k];
            field(" size=", n); field(" null=", p == NULL); field(" nonzero=", nonzero); field(" align=", (DWORD)p & 7);
            SLOT(COUNT, blob, 2)(blob);
        } else text(blob == NULL ? " null" : " kept");
        end_row();
    }
    D3DCreateBlob(4, &blob);
    { void *found = KEPT; 
      field("addref ", SLOT(COUNT, blob, 1)(blob)); field(" release ", SLOT(COUNT, blob, 2)(blob));
      field(" unknown ", SLOT(QUERY, blob, 0)(blob, unknown, &found)); field(" same ", found == blob); found = KEPT;
      field(" iid ", SLOT(QUERY, blob, 0)(blob, blob_iid, &found)); field(" same ", found == blob); found = KEPT;
      field(" other ", SLOT(QUERY, blob, 0)(blob, other, &found)); field(" found ", (DWORD)found);
      field(" release ", SLOT(COUNT, blob, 2)(blob)); field(" release ", SLOT(COUNT, blob, 2)(blob)); field(" release ", SLOT(COUNT, blob, 2)(blob)); end_row(); }
    for (i = 0; i < MANY(TAGS); i++) { static char one[24] = "ZZZZ "; for (k = 0; k < 4; k++) one[5 + k] = TAGS[i][k]; one[9] = 0; parts("one", one); }
    parts("all", ALL);
    parts("back", BACK);
    parts("twice", "ISGN4 ISGN8 OSGN4 OSGN8 PCSG4 PCSG8 SDBG4 SDBG8 PRIV4 PRIV8 RTS04 RTS08");
    parts("sizes", "ISGN0 OSGN1 PCSG3 SDBG5 PRIV7 RTS00");
    parts("oldnew", "ISG1 ISGN OSG5 OSGN PSG1 PCSG");
    parts("empty", "");
    for (k = 0; k < 2; k++) {
        size = build(k ? BACK : ALL);
        for (i = 0; i < 64; i++) { field(k ? "strip.back " : "strip.all ", i); go("", 1, box, size, 0, i); }
    }
    for (i = 6; i < 32; i++) { field("strip.high ", i); go("", 1, box, size, 0, 1u << i); }
    size = build("ISGN1 SHDR3 PRIV7 STAT2 OSGN5"); go("strip.odd", 1, box, size, 0, 8);
    for (i = 0; i < MANY(TAGS); i++) { static char one[24] = "ZZZZ "; for (k = 0; k < 4; k++) one[5 + k] = TAGS[i][k]; one[9] = 0; size = build(one); for (k = 0; k < 6; k++) { text(one); field(" strip ", 1u << k); go("", 1, box, size, 0, 1u << k); } }
    size = build(""); go("strip.empty", 1, box, size, 0, 0);
    /* 旗 */
    size = build("ISGN SHDR");
    for (i = 0; i < 32; i++) { field("flags ", i); go("", 0, box, size, 0, 1u << i); }
    /* 置く */
    g_content = "abcdefghijkl"; 
    for (k = 0; k < 3; k++) {
        static const char *const HOLD[] = {"ISGN SHDR", "ISGN PRIV SHDR", "ISGN PRIV1 SHDR PRIV"};
        static const DWORD LEN[] = {0, 1, 3, 4, 5, 8};
        size = build(HOLD[k]);
        for (i = 0; i < 6; i++) { g_content_size = LEN[i]; text("set <"); text(HOLD[k]); field("> ", LEN[i]); go("", 2, box, size, 10, 0); }
    }
    g_content_size = 4;
    size = build("ISGN SHDR");
    for (i = 0; i < MANY(PARTS); i++) { field("set.part ", PARTS[i]); go("", 2, box, size, PARTS[i], 0); }
    for (i = 0; i < 32; i++) { field("set.flags ", i); go("", 2, box, size, 10, 1u << i); }
    g_content = NULL; go("set.null", 2, box, size, 10, 0); g_content_size = 0; go("set.null0", 2, box, size, 10, 0); go("set.null.part", 2, box, size, 0, 0);
    g_content = "abcdefghijkl"; g_content_size = 4;
    /* 壊れた入れ物 */
    size = build("ISGN SHDR");
    for (i = 0; i <= size + 8; i++) malformed("len ", i);
    for (i = 0; i < 18; i++) {
        static const signed char D[] = {-1, 1, 4, 100};
        for (k = 0; k < 4; k++) {
            size = build("ISGN SHDR"); box[i] += (DWORD)(int)D[k]; field("word ", i); field("+", (DWORD)(int)D[k]); malformed(" bare ", size);
            if (i == 0 || i > 4) { DWORD total = box[6]; box[6] = size; { DWORD sum[4], j; box[6] = total; checksum((unsigned char *)box + 20, size - 20, sum); for (j = 0; j < 4; j++) box[1 + j] = sum[j]; } field("word ", i); field("+", (DWORD)(int)D[k]); malformed(" sealed ", size); }
        }
    }
    for (i = 0; i < 5; i++) { static const DWORD N[] = {0, 1, 3, 0x40000000, 0xffffffff}; size = build("ISGN SHDR"); box[7] = N[i]; seal(box); field("count ", N[i]); malformed(" ", size); }
    { static const DWORD N[] = {0, 1, 28, 32, 39, 41, 42, 44, 56, 64, 72, 73, 0x7ffffffc, 0xfffffff8, 0xfffffffc, 0xffffffff}; for (i = 0; i < MANY(N); i++) { size = build("ISGN SHDR"); box[9] = N[i]; seal(box); field("second at ", N[i]); malformed(" ", size); } }
    { static const DWORD N[] = {0, 1, 7, 9, 12, 16, 0x7ffffffc, 0xfffffff8, 0xffffffff}; for (i = 0; i < MANY(N); i++) { size = build("ISGN SHDR"); box[15] = N[i]; seal(box); field("second size ", N[i]); malformed(" ", size);
        size = build("ISGN SHDR"); box[11] = N[i]; seal(box); field("first size ", N[i]); malformed(" ", size); } }
    size = build("ISGN SHDR");
    for (i = 0; i < size; i++) odd[i + 1] = ((unsigned char *)box)[i];
    go("odd", 0, odd + 1, size, 0, 0);
    go("odd.strip", 1, odd + 1, size, 0, 0);
    go("sizes.odd", 0, box, build("ZZZZ1 ISGN5 OSGN2"), 2, 0);
    /* NULL */
    for (i = 0; i < 7; i++) { field("null.data ", i); go("", (int)i, NULL, size, i == 2 ? 10 : 0, 0); field("null.both ", i); go("", (int)i, NULL, 0, i == 2 ? 10 : 0, 0); }
    g_out = NULL;
    for (i = 0; i < 8; i++) { field("null.out ", i); go("", (int)i, box, size, i == 2 ? 10 : 0, 0); field("null.out.bad ", i); go("", (int)i, box, 3, i == 2 ? 10 : 0, 0); }
    put("p1: end\r\n");
    ExitProcess(42);
}
