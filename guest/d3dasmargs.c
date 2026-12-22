/*
 * D3DDisassemble の、断る引数の順番を確かめる: 旗・NULL・読めない番地・大きさ・検査和・印の 10 の誤りの、2 つまでの全ての組。
 */
#include "dxbc.h"
#include "sehseen.h"

IMPORT DWORD WINAPI D3DDisassemble(const void *data, DWORD size, DWORD flags, const char *comments, void **blob);

/* 書かれていないことの印。 */
#define KEPT ((void *)0xAAAAAAAAu)
#define BLOB(type, blob, slot) ((type(WINAPI *)(void *))(*(void ***)(blob))[slot])(blob)

enum { FLAG, NULL_DATA, BAD_DATA, EMPTY, SHORT, SUM, BAD_COMMENTS, NULL_BLOB, BAD_BLOB, TAG, FAULTS };

/* ps_5_0 の、空の署名と命令の無い本体。 */
static DWORD whole[] = {0x43425844, 0, 0, 0, 0, 1, 92, 3, 44, 60, 76, 0x4E475349, 8, 0, 8, 0x4E47534F, 8, 0, 8, 0x58454853, 8, 0x50, 2};
static DWORD changed[sizeof whole / sizeof whole[0]];

static struct {
    const void *data;
    DWORD size, flags;
    const char *comments;
    void **blob;
    DWORD result;
} asked;

static void *made;

static void disassemble(void) {
    asked.result = D3DDisassemble(asked.data, asked.size, asked.flags, asked.comments, asked.blob);
}

/* DLL の中の例外: 番号と、読んだか書いたかを書いて抜け出す。 */
static int __cdecl on_raise(ExceptionRecord *record, Registration *frame, Context *context, void *dispatcher) {
    (void)context;
    (void)dispatcher;
    if ((record->flags & 6u) != 0) {
        return CONTINUE_SEARCH;
    }
    line(" raised", record->code);
    line(" write", record->info[0]);
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void ask(const char *name, DWORD value) {
    Registration frame;
    line(name, value);
    made = KEPT;
    SetLastError(1234);
    if (attempt(&frame, on_raise, disassemble) == 0) {
        line(" result", asked.result);
    }
    line(" error", GetLastError());
    if (made == KEPT || made == NULL) {
        put(made == NULL ? " null\r\n" : " kept\r\n");
    } else {
        line(" size", BLOB(DWORD, made, 4));
        BLOB(DWORD, made, 2);
    }
}

/* 誤りの組 `faults` のある引数での答え。 */
static void combine(DWORD faults) {
    DWORD i;
    for (i = 0; i < sizeof whole / sizeof whole[0]; i++) {
        changed[i] = whole[i];
    }
    changed[1] ^= faults >> SUM & 1;
    changed[0] ^= faults >> TAG & 1;
    asked.data = faults >> NULL_DATA & 1 ? NULL : faults >> BAD_DATA & 1 ? (void *)16 : changed;
    asked.size = faults >> EMPTY & 1 ? 0 : faults >> SHORT & 1 ? sizeof whole - 1 : sizeof whole;
    asked.flags = faults >> FLAG & 1 ? 8 : 0;
    asked.comments = faults >> BAD_COMMENTS & 1 ? (const char *)32 : NULL;
    asked.blob = faults >> NULL_BLOB & 1 ? NULL : faults >> BAD_BLOB & 1 ? (void **)48 : &made;
    ask("faults", faults);
}

void entry(void) {
    static const DWORD HEADS[] = {0x43425844, 0xfeff0901, 0, 0xffff0200, 0xfffe0300};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    seal(whole);
    for (i = 0; i < FAULTS; i++) {
        for (k = 0; k <= i; k++) {
            combine(1u << i | 1u << k);
        }
    }
    combine(0);
    /* 小さい入れ物。4 バイトまでは、9 の代の本体の頭でも断る。 */
    for (i = 0; i < 5; i++) {
        for (k = 1; k < 92; k += k < 5 ? 1 : 13) {
            if (i < 3 || k <= 4) {
                combine(0);
                changed[0] = HEADS[i];
                asked.size = k;
                ask("size", k);
            }
        }
    }
    ExitProcess(42);
}
