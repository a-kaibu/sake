#include "d3dcompiler.h"
#include "sehseen.h"
#define MANY(x) (sizeof(x) / sizeof((x)[0]))
static void *blob;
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
    Registration frame;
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

IMPORT void *WINAPI VirtualAlloc(void *address, DWORD size, DWORD type, DWORD protect);
IMPORT int WINAPI VirtualProtect(void *address, DWORD size, DWORD protect, DWORD *old);
static DWORD big[60000];
static const char ALPHA[] = "ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789abcdefghijklmnopqrstuvwxyz_";
static void tag_text(DWORD tag) { char t[6]; int k; t[0] = ' '; for (k = 0; k < 4; k++) { char c = (char)(tag >> 8 * k); t[1 + k] = c; } t[5] = 0; text(t); }
/* first が最も速く変わる順に、印だけの違う区画を many 個ずつ入れた入れ物を作り、部品と剥がし方の答えを見る。 */
static void sweep(DWORD letters, DWORD many) {
    DWORD total = letters * letters * letters * letters, from, i, k;
    for (from = 0; from < total; from += many) {
        DWORD n = total - from < many ? total - from : many, at = 32 + 4 * n;
        for (i = 0; i < n; i++) {
            DWORD v = from + i, tag = 0; for (k = 0; k < 4; k++) { tag |= (DWORD)(unsigned char)ALPHA[v % letters] << 8 * k; v /= letters; }
            big[8 + i] = at; big[at / 4] = tag; big[at / 4 + 1] = 4; big[at / 4 + 2] = tag; at += 12;
        }
        big[0] = 0x43425844u; big[5] = 1; big[6] = at; big[7] = n; seal(big);
        for (i = 0; i < 17; i++) {
            DWORD part = i < 13 ? i : 0x8000 + i - 13; void *b = KEPT; DWORD r = D3DGetBlobPart(big, at, part, 0, &b);
            if (r == 0) { const DWORD *w = SLOT(POINTER, b, 3)(b); field("sweep part ", part); if (w[0] == 0x43425844u) { for (k = 0; k < w[7]; k++) tag_text(w[(w[8 + k]) / 4]); } else tag_text(w[0]); end_row(); SLOT(COUNT, b, 2)(b); }
            else if (r != 0x80004005u) { field("sweep part ", part); field(" failed ", r); end_row(); }
        }
        { void *b = KEPT; DWORD r = D3DStripShader(big, at, 0xffffffffu, &b);
          if (r != 0) { field("sweep strip failed ", r); end_row(); }
          else { const DWORD *w = SLOT(POINTER, b, 3)(b); if (w[7] != n) { DWORD j = 0; for (i = 0; i < n; i++) { DWORD tag = big[big[8 + i] / 4]; if (j < w[7] && w[w[8 + j] / 4] == tag) { j++; continue; }
                 text("sweep gone"); tag_text(tag); for (k = 0; k < 32; k++) { static DWORD one[32]; void *c = KEPT; one[0] = 0x43425844u; one[5] = 1; one[6] = 48; one[7] = 1; one[8] = 36; one[9] = tag; one[10] = 4; one[11] = tag; seal(one); if (D3DStripShader(one, 48, 1u << k, &c) == 0) { if (SLOT(COUNT, c, 4)(c) == 32) field(" flag ", k); SLOT(COUNT, c, 2)(c); } } end_row(); } }
                 SLOT(COUNT, b, 2)(b); } }
    }
}
void entry(void) {
    DWORD i, k, size;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    g_out = &blob; g_content = "abcdefghijkl"; g_content_size = 4;
    { static const char *const MIX[] = {"ISG1 OSGN", "ISGN OSG5", "ISGN OSG1 PCSG", "OSG1 OSGN", "OSGN OSG1", "OSG1 OSG5 OSGN", "OSG5 OSG1", "PCSG PSG1", "ISGN ISG1", "ISG1 OSG1 OSG5 PCSG PSG1", "OSG5 PSG1 ISG1", "PCSG8 PSG14 PSG15 ISGN OSGN ISG10"};
      for (k = 0; k < MANY(MIX); k++) for (i = 0; i < 5; i++) { size = build(MIX[k]); text("mix <"); text(MIX[k]); field("> ", i); go("", 0, box, size, i, 0); } }
    for (i = 0x20; i < 0x34; i++) { size = build("ISGN"); put_size(0x28, 0); box[6] = i; seal(box); field("one, total ", i); go(" get", 0, box, i, 0, 0); field("one, total ", i); go(" strip", 1, box, i, 0, 0); }
    for (i = 0x20; i < 0x3c; i++) { size = build("ISGN0 SHDR"); put_size(0x34, 0); box[6] = i; seal(box); field("two, total ", i); go(" strip", 1, box, i, 0, 0); }
    size = build("ISGN SHDR");
    for (i = 3; i < 7; i++) { size = build("SHDR"); text("missing "); go(NAMES[i], (int)i, box, size, 0, 0); }
    /* 余った一バイト: ページの終わりの先は読むか */
    { unsigned char *page = VirtualAlloc(NULL, 8192, 0x3000, 4); DWORD old, j; VirtualProtect(page + 4096, 4096, 1, &old);
      for (k = 0; k < 2; k++) { size = build("ISGN SHDR"); put_size(0x3c, 8 + k); seal(box); for (j = 0; j < size; j++) page[4096 - size + j] = ((unsigned char *)box)[j]; field("edge ", k); go(" strip", 1, page + 4096 - size, size, 0, 0); field("edge ", k); go(" get", 0, page + 4096 - size, size, 0, 0); }
      size = build("ISGN SHDR"); box[6] = size + 1; for (j = 0; j < size; j++) page[4096 - size + j] = ((unsigned char *)box)[j]; go("edge total over", 0, page + 4096 - size, size + 1, 0, 0);
      size = build("ISGN"); box[7] = 0x3ff00000; seal(box); go("many", 0, box, size, 0, 0); }
    size = build("ISGN SHDR");
    text("null data, bad out"); g_out = (void **)8;
    go("", 0, NULL, size, 0, 0);
    for (i = 0; i < 8; i++) { DWORD part = i == 2 ? 10 : 0; text(NAMES[i]); go(" bad out", (int)i, box, size, part, 0); }
    for (i = 0; i < 7; i++) { DWORD part = i == 2 ? 10 : 0; size = build("SHDR"); text(NAMES[i]); go(" bad out, missing", (int)i, box, size, part, 0); size = build("SHDR"); box[5] = 9; text(NAMES[i]); go(" bad out, bad box", (int)i, box, size, part, 0); }
    g_out = &blob;
    for (i = 0; i < 7; i++) { DWORD part = i == 2 ? 10 : 0; text(NAMES[i]); go(" bad data", (int)i, (void *)8, size, part, 0); text(NAMES[i]); go(" bad data, short", (int)i, (void *)8, 31, part, 0); text(NAMES[i]); go(" bad data, part", (int)i, (void *)8, size, 0x7fff, 0); }
    size = build("ISGN SHDR");
    text("set"); g_content = (void *)8; go(" bad content", 2, box, size, 10, 0); size = build("ISGN SHDR"); box[1] = 0; text("set"); go(" bad content, bad sum", 2, box, size, 10, 0); g_content = "abcd";
    for (i = 0; i < 4; i++) { size = build("ISGN SHDR"); text(NAMES[i]); go(" total over", (int)i, box, 0x7fffff00, i == 2 ? 10 : 0, 0); }
    size = build("ISGN SHDR"); g_content_size = 0xffffffff; go("set huge ffffffff", 2, box, size, 10, 0); g_content_size = 0xfffffff0; go("set huge fffffff0", 2, box, size, 10, 0); g_content_size = 0x7fffffff; go("set huge 7fffffff", 2, box, size, 10, 0); g_content_size = 4;
    text("sweep 36"); end_row();
    sweep(36, 4096);
    text("far"); end_row();
    { static const DWORD N[] = {0x80000000u, 0xfffff000u, 0xffffffe0u, 0xfffffff0u, 0xfffffff8u, 0xfffffffcu, 0xffffffffu};
      for (i = 0; i < 7; i++) { size = build("ISGN SHDR"); put_size(0x3c, N[i]); seal(box); field("far ", N[i]); go(" get", 0, box, size, 0, 0); }
      for (i = 0; i < 7; i++) { size = build("ISGN SHDR"); put_size(0x2c, N[i]); seal(box); field("far first ", N[i]); go(" get", 0, box, size, 0, 0); }
      size = build("ISGN SHDR"); put_size(0x2c, 0xfffffff0u); box[9] = 0x28 + 8 - 0x10; seal(box); go("back", 1, box, size, 0, 0);
      size = build("ISGN SHDR"); put_size(0x2c, 0xfffffff8u); box[9] = 0x28; seal(box); go("same", 1, box, size, 0, 0);
      for (i = 0; i < 7; i++) { size = build("ISGN SHDR"); put_size(0x3c, N[i]); seal(box); field("far ", N[i]); go(" strip", 1, box, size, 0, 0); }
    }
    text("end"); end_row();
    ExitProcess(42);
}
