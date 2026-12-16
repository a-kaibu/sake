/* Native v6 progress observation only. q0/q1 query twice; c0/c1 create first.
 * The digit selects bare static loading or size-8 ICC_PROGRESS_CLASS init.
 * Each mode is a fresh process; windows stay hidden; no external input. */
#include "out.h"

typedef __WCHAR_TYPE__ WCHAR;
typedef LONG (WINAPI *WindowProc)(HANDLE, DWORD, DWORD, LONG);
struct Init { DWORD size, groups; };
struct Class {
    DWORD size, style;
    WindowProc proc;
    int class_extra, window_extra;
    HANDLE owner, icon, cursor, background;
    const WCHAR *menu, *name;
    HANDLE small_icon;
};

_Static_assert(sizeof(struct Init) == 8, "INITCOMMONCONTROLSEX x86 size");
_Static_assert(sizeof(struct Class) == 48, "WNDCLASSEXW x86 size");
_Static_assert(sizeof(WCHAR) == 2, "UTF-16 code unit");

IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT BOOL WINAPI GetModuleHandleExW(DWORD flags, const WCHAR *address, HANDLE *module);
IMPORT BOOL WINAPI InitCommonControlsEx(const struct Init *info);
IMPORT BOOL WINAPI GetClassInfoExW(HANDLE module, const WCHAR *name, struct Class *info);
IMPORT unsigned short WINAPI RegisterClassExW(const struct Class *info);
IMPORT LONG WINAPI DefWindowProcW(HANDLE window, DWORD message, DWORD wp, LONG lp);
IMPORT HANDLE WINAPI CreateWindowExW(DWORD ex_style, const WCHAR *class_name, const WCHAR *title,
    DWORD style, int x, int y, int width, int height, HANDLE parent, HANDLE menu,
    HANDLE instance, void *param);
IMPORT LONG WINAPI SendMessageW(HANDLE window, DWORD message, DWORD wp, LONG lp);
IMPORT BOOL WINAPI DestroyWindow(HANDLE window);

#define MARK 0xdeadu
#define AGAIN 0xbeefu
#define ICC_PROGRESS_CLASS 0x00000020u
#define WS_POPUP 0x80000000u
#define WS_CHILD 0x40000000u
#define PBM_SETPOS (0x0400u + 2u)
#define PBM_GETPOS (0x0400u + 8u)

static const WCHAR parent_name[] = L"SakeProgressObservationParent";
static const WCHAR progress_name[] = L"msctls_progress32";
static struct Class parent_info, queries[2];

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void flag_error(const char *row, BOOL ok, DWORD error) {
    field(row, (DWORD)(ok != FALSE));
    field(" error=", error);
    put("\r\n");
}

static LONG WINAPI parent_proc(HANDLE window, DWORD message, DWORD wp, LONG lp) {
    return DefWindowProcW(window, message, wp, lp);
}

static HANDLE make_parent(HANDLE instance) {
    parent_info.size = (DWORD)sizeof(parent_info);
    parent_info.proc = parent_proc;
    parent_info.owner = instance;
    parent_info.name = parent_name;
    if (!RegisterClassExW(&parent_info))
        ExitProcess(44);
    return CreateWindowExW(0, parent_name, L"", WS_POPUP, 0, 0, 220, 60, NULL, NULL, instance, NULL);
}

static void print_query(const char *row, BOOL ok, DWORD error, const struct Class *info, HANDLE owner) {
    field(row, (DWORD)(ok != FALSE));
    field(" error=", error);
    field(" style=", ok ? info->style : 0);
    field(" class_extra=", ok ? (DWORD)info->class_extra : 0);
    field(" window_extra=", ok ? (DWORD)info->window_extra : 0);
    field(" owner=", (DWORD)(ok && info->owner == owner));
    field(" proc=", (DWORD)(ok && info->proc != NULL));
    put("\r\n");
}

static void query_repeat(HANDLE owner) {
    BOOL first, second;
    DWORD first_error, second_error;
    queries[0].size = (DWORD)sizeof(queries[0]);
    queries[1].size = (DWORD)sizeof(queries[1]);
    SetLastError(MARK);
    first = GetClassInfoExW(owner, progress_name, &queries[0]);
    first_error = GetLastError();
    SetLastError(AGAIN);
    second = GetClassInfoExW(owner, progress_name, &queries[1]);
    second_error = GetLastError();
    print_query("query1 ok=", first, first_error, &queries[0], owner);
    print_query("query2 ok=", second, second_error, &queries[1], owner);
    field("relation same_proc=", (DWORD)(first && second && queries[0].proc && queries[0].proc == queries[1].proc));
    put("\r\n");
}

static void create_first(HANDLE parent, HANDLE instance) {
    HANDLE child;
    BOOL ok;
    DWORD error, initial, initial_error, prior, set_error, current, current_error;
    SetLastError(MARK);
    child = CreateWindowExW(0, progress_name, L"", WS_CHILD, 0, 0, 160, 20, parent, NULL, instance, NULL);
    error = GetLastError();
    flag_error("child ok=", child != NULL, error);
    if (child != NULL) {
        SetLastError(MARK);
        initial = (DWORD)SendMessageW(child, PBM_GETPOS, 0, 0);
        initial_error = GetLastError();
        SetLastError(AGAIN);
        prior = (DWORD)SendMessageW(child, PBM_SETPOS, 37, 0);
        set_error = GetLastError();
        SetLastError(MARK);
        current = (DWORD)SendMessageW(child, PBM_GETPOS, 0, 0);
        current_error = GetLastError();
        field("position initial=", initial);
        field(" initial_error=", initial_error);
        field(" prior=", prior);
        field(" set_error=", set_error);
        field(" current=", current);
        field(" current_error=", current_error);
        put("\r\n");
        SetLastError(MARK);
        ok = DestroyWindow(child);
        error = GetLastError();
        flag_error("destroy_child ok=", ok, error);
    }
    SetLastError(MARK);
    ok = DestroyWindow(parent);
    error = GetLastError();
    flag_error("destroy_parent ok=", ok, error);
}

void entry(void) {
    const char *cmd = GetCommandLineA();
    DWORD n = length(cmd), error;
    char mode, variant;
    struct Init init = { (DWORD)sizeof(struct Init), ICC_PROGRESS_CLASS };
    HANDLE owner = NULL, parent = NULL, instance = GetModuleHandleA(NULL);
    BOOL ok = FALSE;
    if (n < 3 || cmd[n - 3] != ' ' || instance == NULL)
        ExitProcess(43);
    mode = cmd[n - 2];
    variant = cmd[n - 1];
    if ((mode != 'q' && mode != 'c') || (variant != '0' && variant != '1'))
        ExitProcess(43);
    /* FROM_ADDRESS | UNCHANGED_REFCOUNT, not an ambiguous DLL basename. */
    if (!GetModuleHandleExW(0x00000006u, (const WCHAR *)InitCommonControlsEx, &owner) || owner == NULL)
        ExitProcess(44);
    if (mode == 'c') {
        parent = make_parent(instance);
        if (parent == NULL)
            ExitProcess(44);
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    SetLastError(MARK);
    if (variant == '1')
        ok = InitCommonControlsEx(&init);
    error = GetLastError();
    field("init called=", (DWORD)(variant == '1'));
    field(" ok=", (DWORD)(ok != FALSE));
    field(" error=", error);
    put("\r\n");
    if (mode == 'q')
        query_repeat(owner);
    else
        create_first(parent, instance);
    ExitProcess(42);
}
