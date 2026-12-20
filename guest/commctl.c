/*
 * comctl32 の初期化を問うゲスト (InitCommonControls・InitCommonControlsEx)。初期化の前と後で、コモン
 * コントロールの窓のクラスが登録されているか (GetClassInfoA、インスタンスは NULL と comctl32 の両方) を書き、
 * InitCommonControlsEx の大きさと種類の組み合わせの答えと最後のエラーを書く。
 */
#include "out.h"

typedef struct {
    DWORD style;
    void *proc;
    int class_extra;
    int window_extra;
    HANDLE instance;
    HANDLE icon;
    HANDLE cursor;
    HANDLE background;
    const char *menu;
    const char *name;
} ClassA;

typedef struct {
    DWORD size;
    DWORD classes;
} InitEx;

IMPORT void WINAPI InitCommonControls(void);
IMPORT BOOL WINAPI InitCommonControlsEx(const InitEx *init);
IMPORT BOOL WINAPI GetClassInfoA(HANDLE instance, const char *name, ClassA *info);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);

#define MARK 1234u

static const char *const names[] = {
    "SysListView32", "SysTreeView32", "msctls_progress32", "ToolbarWindow32", "msctls_statusbar32",
    "msctls_trackbar32", "msctls_updown32", "SysTabControl32", "SysHeader32", "tooltips_class32",
    "ReBarWindow32", "SysAnimate32", "msctls_hotkey32", "SysDateTimePick32", "SysMonthCal32",
    "ComboBoxEx32", "SysIPAddress32", "SysPager", "NativeFontCtl", "SysLink", "Button", "Edit",
};

static void classes(const char *when) {
    HANDLE comctl = GetModuleHandleA("comctl32.dll");
    DWORD i;
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        ClassA info;
        BOOL by_null, by_comctl;
        SetLastError(MARK);
        by_null = GetClassInfoA(NULL, names[i], &info);
        SetLastError(MARK);
        by_comctl = GetClassInfoA(comctl, names[i], &info);
        put(when);
        put(".");
        put(names[i]);
        put(" null=");
        put_hex((DWORD)by_null);
        put(" comctl=");
        put_hex((DWORD)by_comctl);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
}

static void init_ex(const char *name, DWORD size, DWORD kinds) {
    InitEx init;
    BOOL got;
    init.size = size;
    init.classes = kinds;
    SetLastError(MARK);
    got = InitCommonControlsEx(&init);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("commctl: start\r\n");
    line("module", GetModuleHandleA("comctl32.dll") != NULL);
    classes("before");
    SetLastError(MARK);
    InitCommonControls();
    line("init.error", GetLastError());
    classes("after");
    init_ex("ex.ok", 8, 0x000000FFu);
    init_ex("ex.all", 8, 0x0000FFFFu);
    init_ex("ex.unknown_bits", 8, 0x80000000u);
    init_ex("ex.zero_kinds", 8, 0);
    init_ex("ex.small", 4, 0x000000FFu);
    init_ex("ex.big", 16, 0x000000FFu);
    put("commctl: end\r\n");
    ExitProcess(42);
}
