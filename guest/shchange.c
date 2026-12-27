/*
 * 変化の知らせ (SHChangeNotify)。知らせの種類と項目の渡し方ごとに、呼んだ後のラストエラーを見る。初めの呼び出しと後の呼び出しが
 * 違うかを見るため、同じ知らせを繰り返す。
 */
#ifdef _WIN64
#include "out.h"
#else
#include "sehseen.h"
#endif

typedef unsigned int UINT;

IMPORT void WINAPI SHChangeNotify(LONG event, UINT flags, const void *first, const void *second);

static const unsigned short WIDE[] = {'C', ':', '\\', 's', 'a', 'k', 'e', '-', 'n', 'o', 'n', 'e', 0};

static void notify(const char *name, LONG event, UINT flags, const void *first, const void *second) {
    SetLastError(0x1234);
    SHChangeNotify(event, flags, first, second);
    line(name, GetLastError());
}

#ifndef _WIN64
/* 触れない番地の項目。どの知らせと渡し方が項目を読むかを見る (例外の番号・読みか書きか・番地)。 */
typedef struct {
    const char *name;
    LONG event;
    UINT flags;
    DWORD first, second;
} Item;

#define BAD 0x1000u

static const char *const HELD = "C:\\sake-none";

static const Item ITEMS[] = {
    {"create-a", 0x2, 0x1, BAD, 0},       {"create-w", 0x2, 0x5, BAD, 0},        {"create-list", 0x2, 0, BAD, 0},
    {"delete", 0x4, 0x1, BAD, 0},         {"mkdir", 0x8, 0x1, BAD, 0},           {"rmdir", 0x10, 0x1, BAD, 0},
    {"attributes", 0x800, 0x1, BAD, 0},   {"updatedir", 0x1000, 0x1, BAD, 0},    {"updateitem", 0x2000, 0x1, BAD, 0},
    {"rename-first", 0x1, 0x1, BAD, 1},   {"rename-second", 0x1, 0x1, 1, BAD},   {"folder-second", 0x20000, 0x1, 1, BAD},
    {"create-second", 0x2, 0x1, 1, BAD},  {"assoc", 0x08000000, 0x1, BAD, BAD},  {"none", 0, 0x1, BAD, BAD},
};

static const Item *now;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* 1 は読める名前に読み替える。 */
static void call(void) {
    SetLastError(0x1234);
    SHChangeNotify(now->event, now->flags, now->first == 1 ? HELD : (const void *)now->first, now->second == 1 ? HELD : (const void *)now->second);
}

static void bad_items(void) {
    DWORD i;
    for (i = 0; i < sizeof ITEMS / sizeof ITEMS[0]; i++) {
        Registration frame;
        now = ITEMS + i;
        put(now->name);
        if (attempt(&frame, on_fault, call) == 0) {
            line(" error", GetLastError());
        } else {
            line(" raised", seen.code);
            line(" write", seen.info[0]);
            line(" at", seen.info[1]);
        }
    }
}
#endif

void entry(void) {
    static const char PATH[] = "C:\\sake-none";
    static const char OTHER[] = "C:\\sake-other";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    notify("assoc", 0x08000000, 0, NULL, NULL);
    notify("create-a", 0x2, 0x1, PATH, NULL);
    notify("create-a", 0x2, 0x1, PATH, NULL);
    notify("assoc", 0x08000000, 0, NULL, NULL);
    notify("create-a", 0x2, 0x1, PATH, NULL);
    notify("create-w", 0x2, 0x5, WIDE, NULL);
    notify("delete", 0x4, 0x1, PATH, NULL);
    notify("mkdir", 0x8, 0x1, PATH, NULL);
    notify("rmdir", 0x10, 0x1, PATH, NULL);
    notify("attributes", 0x800, 0x1, PATH, NULL);
    notify("updatedir", 0x1000, 0x1, PATH, NULL);
    notify("updateitem", 0x2000, 0x1, PATH, NULL);
    notify("rename", 0x1, 0x1, PATH, OTHER);
    notify("flush", 0x2, 0x1001, PATH, NULL);
    notify("none", 0, 0, NULL, NULL);
    notify("assoc-flush", 0x08000000, 0x1000, NULL, NULL);
    notify("null-path", 0x2, 0x1, NULL, NULL);
#ifndef _WIN64
    bad_items();
#endif
    put("finished\r\n");
    ExitProcess(42);
}
