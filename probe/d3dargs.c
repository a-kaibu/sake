#include "dxbc.h"
#include "sehseen.h"
IMPORT DWORD WINAPI D3DDisassemble(const void *, DWORD, DWORD, const char *, void **);
IMPORT const char *WINAPI GetCommandLineA(void);
#define CALL0(object, slot) (((DWORD(WINAPI **)(void *))(*(void **)(object)))[slot](object))
static DWORD box[64], other[64];
static char held[4096];
static DWORD kept;
static void flush(void) { DWORD w; WriteFile(out, held, kept, &w, NULL); kept = 0; }
static void text(const char *t) { while (*t != 0) held[kept++] = *t++; }
static void number_(DWORD v) { char d[12]; int n = 0; do { d[n++] = (char)('0' + v % 10); v /= 10; } while (v != 0); while (n > 0) held[kept++] = d[--n]; }
static void hexw(DWORD v) { int i; for (i = 28; i >= 0; i -= 4) held[kept++] = "0123456789abcdef"[v >> i & 15]; }
static struct { const void *data; DWORD size, flags; const char *notes; void **blob; DWORD result; } now;
static void *made;
static DWORD where, kind;
static void run(void) { now.result = D3DDisassemble(now.data, now.size, now.flags, now.notes, now.blob); }
static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context; (void)dispatcher;
    if ((record->flags & 6u) != 0) return CONTINUE_SEARCH;
    kind = record->info[0]; where = record->info[1];
    unwind_to(frame, record, 0);
    resume_at(frame);
}
static DWORD call(void) {
    Registration frame; made = (void *)1;
    if (attempt(&frame, on_raise, run) != 0) return 0xDEAD0000 | kind;
    return now.result;
}
void entry(void) {
    static const DWORD HEAD[] = {0x43425844, 0, 0, 0, 0, 1, 0, 3, 44, 60, 76, 0x4E475349, 8, 0, 8, 0x4E47534F, 8, 0, 8, 0x58454853, 8, 0x50, 2};
    const char *line = GetCommandLineA(); DWORD i, first = 0, k, j;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    while (*line != 0 && *line != ' ') line++;
    while (*line == ' ') line++;
    for (; *line >= '0' && *line <= '9'; line++) first = first * 10 + (DWORD)(*line - '0');
    for (i = 0; i < 23; i++) box[i] = HEAD[i];
    box[6] = 23 * 4; seal(box);
    for (i = first; i < 1024; i++) {
        /* 0 flags, 1-2 data NULL/bad ptr, 3 size0, 4 short, 5 checksum, 6 comments bad, 7 blob NULL, 8 blob bad, 9 tag */
        for (j = 0; j < 23; j++) other[j] = box[j];
        if (i & 32) other[1] ^= 1;
        if (i & 512) other[0] ^= 1;
        now.data = i & 2 ? NULL : i & 4 ? (void *)16 : other; now.size = i & 8 ? 0 : i & 16 ? 91 : 92; now.flags = i & 1 ? 8 : 0;
        now.notes = i & 64 ? (const char *)32 : NULL; now.blob = i & 128 ? NULL : i & 256 ? (void **)48 : &made;
        text("#"); number_(i); text(" "); flush();
        k = call(); hexw(k); if (k >> 16 == 0xDEAD) { text(" at "); hexw(where & ~15u); }
        text(made == NULL ? " null" : made == (void *)1 ? " kept" : " made"); text("\n"); flush();
    }
    if (first < 1024) first = 1024;
    for (i = first; i < 1024 + 4 * 65536; i++) {
        DWORD set = (i - 1024) >> 16, low = i & 0xffff, w = set == 0 ? low << 16 | 0x200 : set == 1 ? low << 16 : set == 2 ? 0xffff0000 | low : 0xfffe0000 | low;
        if (i % 4096 == 1024) { text("#"); number_(i); text(" mark\n"); flush(); }
        for (j = 0; j < 23; j++) other[j] = j == 0 ? w : 0xffff;
        now.data = other; now.size = 92; now.flags = 0; now.notes = NULL; now.blob = &made;
        k = call();
        if (k != 0x80004005) { text("#"); number_(i); text(" word "); hexw(w); text(" "); hexw(k); text(made == NULL ? " null" : made == (void *)1 ? " kept" : " made"); text("\n"); flush(); }
        if (made > (void *)1) CALL0(made, 2);
    }
    {
        static const DWORD SIZES[] = {1, 2, 3, 4, 5, 7, 8, 12, 31, 32, 91};
        static const DWORD WORDS[] = {0xffff0200, 0xfffe0300, 0x43425844, 0xfeff0901, 0, 0x656e6f4e};
        for (i = 0; i < 66; i++) {
            for (j = 0; j < 23; j++) other[j] = j == 0 ? WORDS[i / 11] : 0xffff;
            now.data = other; now.size = SIZES[i % 11];
            text("#"); number_(900000 + i); text(" size "); hexw(WORDS[i / 11]); text(" "); number_(now.size); text(" "); flush(); k = call(); hexw(k); text(made == NULL ? " null" : made == (void *)1 ? " kept" : " made"); text("\n"); flush();
        }
    }
    ExitProcess(42);
}
