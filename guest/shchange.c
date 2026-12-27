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
IMPORT BOOL WINAPI VirtualProtect(void *address, SIZE_T size, DWORD protect, DWORD *old);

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
    {"dword", 0x2, 0x3, BAD, BAD},        {"printer-a", 0x2, 0x2, BAD, 0},       {"printer-w", 0x2, 0x6, BAD, 0},
    {"open-a", 0x2, 0x1, 2, 0},           {"open-w", 0x2, 0x5, 2, 0},            {"open-list", 0x2, 0, 3, 0},
    {"empty-list", 0x2, 0, 4, 0},
    {"type-4", 0x2, 0x4, BAD, 0},         {"type-7", 0x2, 0x7, BAD, 0},          {"type-ff", 0x2, 0xFF, BAD, 0},
    {"type-103", 0x2, 0x103, BAD, 0},     {"type-4-text", 0x2, 0x4, 2, 0},      {"type-7-text", 0x2, 0x7, 2, 0},
    {"type-4-list", 0x2, 0x4, 3, 0},      {"type-7-list", 0x2, 0x7, 3, 0},      {"type-4-empty", 0x2, 0x4, 4, 0},
    {"type-8", 0x2, 0x8, BAD, 0},         {"type-10", 0x2, 0x10, BAD, 0},       {"type-7f", 0x2, 0x7F, BAD, 0},
    {"type-ff-second", 0x2, 0xFF, 0, BAD},
};

static const Item *now;

/* 読める 1 ページの後ろに読めないページを置き、終わりの NUL の無い文字列と、長さがページを越える ITEMIDLIST を作る。 */
static const void *item(DWORD value, unsigned char *end) {
    switch (value) {
    case 1:
        return HELD;
    case 2:
        end[-4] = end[-3] = end[-2] = end[-1] = 'A';
        return end - 4;
    case 3:
        end[-4] = 16;
        end[-3] = 0;
        end[-2] = end[-1] = 'A';
        return end - 4;
    case 4:
        end[-2] = end[-1] = 0;
        return end - 2;
    default:
        return (const void *)value;
    }
}

static unsigned char *edge;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void call(void) {
    SetLastError(0x1234);
    SHChangeNotify(now->event, now->flags, item(now->first, edge), item(now->second, edge));
}

static void bad_items(void) {
    DWORD i, old;
    edge = (unsigned char *)VirtualAlloc(NULL, 8192, 0x3000u, 4) + 4096;
    VirtualProtect(edge, 4096, 1, &old);
    for (i = 0; i < sizeof ITEMS / sizeof ITEMS[0]; i++) {
        Registration frame;
        now = ITEMS + i;
        put(now->name);
        if (attempt(&frame, on_fault, call) == 0) {
            line(" error", GetLastError());
        } else {
            line(" raised", seen.code);
            line(" write", seen.info[0]);
            /* 読めないページの番地は実行ごとに変わるので、その始まりからの差にする。 */
            line(" at", seen.info[1] == BAD ? BAD : seen.info[1] - (DWORD)edge);
        }
    }
}
#endif

void entry(void) {
    static const char PATH[] = "C:\\sake-none";
    static const char OTHER[] = "C:\\sake-other";
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    notify("invalid-first", 0x08000000, 0xFF, NULL, NULL);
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
    notify("type-4-null", 0x2, 0x4, NULL, NULL);
    notify("type-8-null", 0x2, 0x8, NULL, NULL);
#ifndef _WIN64
    bad_items();
#endif
    put("finished\r\n");
    ExitProcess(42);
}
