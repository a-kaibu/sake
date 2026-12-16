/*
 * Native observation only: common control class visibility, one query per process.
 * Arguments: b (no init), m (WinMine's mask), t (tab only), i (short size),
 * followed by a fixed query row 00..17. No window creation or game input.
 */
#include "out.h"

typedef __WCHAR_TYPE__ WCHAR;
struct Init { DWORD size, groups; };
struct ClassInfo { DWORD fields[12]; };

_Static_assert(sizeof(struct Init) == 8, "INITCOMMONCONTROLSEX x86 size");
_Static_assert(sizeof(struct ClassInfo) == 48, "WNDCLASSEXW x86 size");
_Static_assert(sizeof(WCHAR) == 2, "UTF-16 code unit");

IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, const WCHAR *address, HANDLE *module);
IMPORT BOOL WINAPI InitCommonControlsEx(const struct Init *info);
IMPORT BOOL WINAPI GetClassInfoExW(HANDLE module, const WCHAR *name, struct ClassInfo *info);

struct Query { const WCHAR *name; BOOL system_namespace; };
static const struct Query queries[] = {
    { L"SysListView32", FALSE },       /* 00 list-view */
    { L"SysHeader32", FALSE },         /* 01 list-view */
    { L"ToolbarWindow32", FALSE },     /* 02 bar */
    { L"msctls_statusbar32", FALSE },   /* 03 bar */
    { L"msctls_trackbar32", FALSE },    /* 04 bar */
    { L"tooltips_class32", FALSE },     /* 05 bar/tab */
    { L"SysTabControl32", FALSE },     /* 06 tab */
    { L"msctls_updown32", FALSE },      /* 07 up-down */
    { L"msctls_progress32", FALSE },    /* 08 progress */
    { L"msctls_hotkey32", FALSE },      /* 09 hotkey */
    { L"SysAnimate32", FALSE },        /* 10 animate */
    { L"ComboBoxEx32", FALSE },        /* 11 ComboBoxEx */
    { L"ReBarWindow32", FALSE },       /* 12 rebar */
    { L"SysPager", FALSE },            /* 13 pager */
    { L"SysTreeView32", FALSE },       /* 14 tree-view: outside both masks */
    { L"SysTabControl32", TRUE },      /* 15 tab: NULL namespace */
    { L"msctls_progress32", TRUE },    /* 16 progress: NULL namespace */
    { L"STATIC", TRUE },               /* 17 intrinsic system control */
};
static struct ClassInfo info;

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

void entry(void) {
    const char *cmd = GetCommandLineA();
    DWORD n = length(cmd);
    char mode, tens, ones;
    unsigned index;
    HANDLE comctl = NULL;
    struct Init init;
    BOOL called, result = FALSE, visible;
    DWORD init_error, query_error;

    if (n < 5 || cmd[n - 5] != ' ' || cmd[n - 3] != ' ')
        ExitProcess(43);
    mode = cmd[n - 4];
    tens = cmd[n - 2];
    ones = cmd[n - 1];
    if (tens < '0' || tens > '9' || ones < '0' || ones > '9')
        ExitProcess(43);
    index = 10u * (unsigned)(tens - '0') + (unsigned)(ones - '0');
    if (index >= sizeof(queries) / sizeof(queries[0]))
        ExitProcess(43);
    if (mode != 'b' && mode != 'm' && mode != 't' && mode != 'i')
        ExitProcess(43);

    /* Use the module owning the resolved import, not an ambiguous v5/v6 basename.
     * FROM_ADDRESS | UNCHANGED_REFCOUNT does not change the module's lifetime. */
    if (!GetModuleHandleExW(0x00000006u, (const WCHAR *)InitCommonControlsEx, &comctl) || comctl == NULL)
        ExitProcess(44);
    init.size = mode == 'i' ? 4u : (DWORD)sizeof(init);
    init.groups = mode == 't' ? 0x00000008u : 0x000016fdu;
    called = mode != 'b';
    SetLastError(0xdeadu);
    if (called)
        result = InitCommonControlsEx(&init);
    init_error = GetLastError();

    info.fields[0] = (DWORD)sizeof(info);
    SetLastError(0xdeadu);
    visible = GetClassInfoExW(queries[index].system_namespace ? NULL : comctl, queries[index].name, &info);
    query_error = GetLastError();

    out = GetStdHandle(STD_OUTPUT_HANDLE);
    field("called=", (DWORD)called);
    field(" init=", (DWORD)(result != FALSE));
    field(" init_error=", init_error);
    field(" visible=", (DWORD)(visible != FALSE));
    field(" query_error=", query_error);
    put("\r\n");
    ExitProcess(42);
}
