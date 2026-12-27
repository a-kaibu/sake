/*
 * 落とされたファイルの一覧 (CF_HDROP) を読む関数 (DragQueryFileA・W、DragQueryPoint、DragFinish) と SHChangeNotify。一覧は
 * DROPFILES を自分で組み立てる。
 */
#include "out.h"

typedef unsigned int UINT;

typedef struct {
    DWORD files;
    LONG x, y;
    BOOL nonclient, wide;
} DROPFILES;

typedef struct {
    LONG x, y;
} POINT_VALUE;

IMPORT UINT WINAPI DragQueryFileA(HANDLE drop, UINT index, char *name, UINT room);
IMPORT UINT WINAPI DragQueryFileW(HANDLE drop, UINT index, unsigned short *name, UINT room);
IMPORT BOOL WINAPI DragQueryPoint(HANDLE drop, POINT_VALUE *point);
IMPORT void WINAPI DragFinish(HANDLE drop);
IMPORT void WINAPI SHChangeNotify(LONG event, UINT flags, const void *first, const void *second);
IMPORT HANDLE WINAPI GlobalAlloc(UINT flags, SIZE_T bytes);
IMPORT void *WINAPI GlobalLock(HANDLE memory);
IMPORT BOOL WINAPI GlobalUnlock(HANDLE memory);
IMPORT UINT WINAPI GlobalFlags(HANDLE memory);

/* 二つ目の名前は長い方にし、切り詰めを見る。 */
static const char NAMES[] = "C:\\a.txt\0C:\\folder\\second name.dat\0";

static HANDLE make(UINT flags, int wide, DWORD offset, int empty) {
    HANDLE memory = GlobalAlloc(flags, 256);
    unsigned char *at = (flags & 2) ? (unsigned char *)GlobalLock(memory) : (unsigned char *)memory;
    DROPFILES *head = (DROPFILES *)(void *)at;
    unsigned i;
    head->files = offset;
    head->x = 12;
    head->y = -34;
    head->nonclient = wide;
    head->wide = wide;
    for (i = 0; !empty && i < sizeof NAMES; i++) {
        if (wide) {
            ((unsigned short *)(void *)(at + offset))[i] = (unsigned char)NAMES[i];
        } else {
            at[offset + i] = (unsigned char)NAMES[i];
        }
    }
    if (flags & 2) {
        GlobalUnlock(memory);
    }
    return memory;
}

static void ask(HANDLE drop, UINT index, UINT room) {
    char narrow[64];
    unsigned short wide[64];
    char shown[65];
    UINT got, i;
    int w;
    line("index", index);
    line("room", room);
    for (w = 0; w < 2; w++) {
        for (i = 0; i < 64; i++) {
            narrow[i] = '#';
            wide[i] = '#';
        }
        SetLastError(0x1234);
        got = w ? DragQueryFileW(drop, index, room == 99 ? NULL : wide, room) : DragQueryFileA(drop, index, room == 99 ? NULL : narrow, room);
        line(w ? "w" : "a", got);
        line("error", GetLastError());
        for (i = 0; i < 40; i++) {
            char c = w ? (char)wide[i] : narrow[i];
            shown[i] = c == 0 ? '|' : c;
        }
        shown[40] = 0;
        put("[");
        put(shown);
        put("]\r\n");
    }
}

static void all(HANDLE drop) {
    POINT_VALUE point = {0, 0};
    BOOL client;
    ask(drop, 0xFFFFFFFFu, 64);
    ask(drop, 0xFFFFFFFFu, 99);
    ask(drop, 0, 64);
    ask(drop, 1, 64);
    ask(drop, 1, 99);
    ask(drop, 1, 0);
    ask(drop, 1, 1);
    ask(drop, 1, 5);
    ask(drop, 1, 24);
    ask(drop, 1, 25);
    ask(drop, 2, 64);
    ask(drop, 2, 99);
    SetLastError(0x1234);
    client = DragQueryPoint(drop, &point);
    line("point", (DWORD)client);
    line("x", (DWORD)point.x);
    line("y", (DWORD)point.y);
    line("error", GetLastError());
}

/* 切り詰めるときの最後のエラーを、ロックの有無と一覧の幅の残りの組で見る。 */
static void cut(HANDLE drop) {
    ask(drop, 0, 1);
    ask(drop, 0, 4);
    ask(drop, 0, 9);
}

void entry(void) {
    HANDLE moveable, fixed, empty;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    moveable = make(0x42, 1, sizeof(DROPFILES), 0);
    all(moveable);
    line("locks", GlobalFlags(moveable) & 0xFF);
    fixed = make(0x40, 0, sizeof(DROPFILES) + 8, 0);
    all(fixed);
    cut(make(0x40, 1, sizeof(DROPFILES), 0));
    cut(make(0x42, 0, sizeof(DROPFILES), 0));
    ask(NULL, 0xFFFFFFFFu, 64);
    ask(NULL, 0, 64);
    empty = make(0x40, 1, sizeof(DROPFILES), 1);
    ask(empty, 0xFFFFFFFFu, 64);
    ask(empty, 0, 64);
    SetLastError(0x1234);
    DragFinish(moveable);
    DragFinish(fixed);
    DragFinish(empty);
    line("finished", GetLastError());
    SetLastError(0x1234);
    SHChangeNotify(0x08000000, 0, NULL, NULL);
    line("notified", GetLastError());
    SetLastError(0x1234);
    SHChangeNotify(0x08000000, 0, NULL, NULL);
    line("again", GetLastError());
    SetLastError(0x1234);
    SHChangeNotify(0x2, 0x5, L"C:\\a.txt", NULL);
    line("path", GetLastError());
    ExitProcess(42);
}
