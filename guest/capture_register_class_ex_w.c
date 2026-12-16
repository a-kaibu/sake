/* Native-only observation for an ordinary app-local class. No windows are
 * created. All descriptors have complete storage, also the short-size case.
 * The program reports statuses, ownership/procedure equality and error codes,
 * never the atom, an address, a handle, or a class name value from Win32. */
#include "out.h"

typedef unsigned short Wide;
typedef LONG (WINAPI *WndProc)(HANDLE, DWORD, DWORD, LONG);

struct WideClass {
    DWORD size, style;
    WndProc proc;
    int class_extra, window_extra;
    HANDLE owner, icon, cursor, background;
    const Wide *menu, *name;
    HANDLE small_icon;
};

struct AnsiClass {
    DWORD style;
    WndProc proc;
    int class_extra, window_extra;
    HANDLE owner, icon, cursor, background;
    LPCSTR menu, name;
};

_Static_assert(sizeof(struct WideClass) == 48, "full i386 WNDCLASSEXW");
_Static_assert(__builtin_offsetof(struct WideClass, owner) == 20, "i386 WNDCLASSEXW instance slot");
_Static_assert(sizeof(struct AnsiClass) == 40, "full i386 WNDCLASSA");

IMPORT HANDLE WINAPI GetModuleHandleW(const Wide *name);
IMPORT unsigned short WINAPI RegisterClassExW(const struct WideClass *cls);
IMPORT unsigned short WINAPI RegisterClassA(const struct AnsiClass *cls);
IMPORT BOOL WINAPI GetClassInfoExW(HANDLE instance, const Wide *name, struct WideClass *cls);
IMPORT BOOL WINAPI GetClassInfoA(HANDLE instance, LPCSTR name, struct AnsiClass *cls);
IMPORT LONG WINAPI DefWindowProcW(HANDLE window, DWORD message, DWORD wp, LONG lp);
IMPORT LONG WINAPI DefWindowProcA(HANDLE window, DWORD message, DWORD wp, LONG lp);

static const Wide folded_first[] = L"SakeObserveWideClass";
static const Wide folded_repeat[] = L"sakeobservewideclass";
static const Wide short_name[] = L"SakeObserveShortClass";
static const Wide cross_name[] = L"SakeObserveCrossClass";
static const char cross_name_a[] = "SakeObserveCrossClass";

static struct WideClass wide_in, wide_out;
static struct AnsiClass ansi_in, ansi_out;

static LONG WINAPI wide_proc(HANDLE window, DWORD message, DWORD wp, LONG lp) {
    return DefWindowProcW(window, message, wp, lp);
}

static LONG WINAPI ansi_proc(HANDLE window, DWORD message, DWORD wp, LONG lp) {
    return DefWindowProcA(window, message, wp, lp);
}

static void field(const char *name, DWORD value) {
    put(name);
    put_hex(value);
}

static void registration(const char *row, unsigned short atom, DWORD error) {
    put(row);
    field(" registered=", (DWORD)(atom != 0));
    field(" error=", error);
    put("\r\n");
}

static void register_w(const char *row, HANDLE instance, const Wide *name, DWORD size, DWORD marker) {
    unsigned short atom;
    DWORD error;
    wide_in.size = size;
    wide_in.proc = wide_proc;
    wide_in.owner = instance;
    wide_in.name = name;
    SetLastError(marker);
    atom = RegisterClassExW(&wide_in);
    error = GetLastError();
    registration(row, atom, error);
}

static void query_w(const char *row, HANDLE instance, const Wide *name, DWORD marker) {
    BOOL found;
    DWORD error;
    wide_out.size = (DWORD)sizeof(wide_out);
    SetLastError(marker);
    found = GetClassInfoExW(instance, name, &wide_out);
    error = GetLastError();
    put(row);
    field(" found=", (DWORD)(found != FALSE));
    field(" owner=", (DWORD)(found && wide_out.owner == instance));
    field(" same_proc=", (DWORD)(found && wide_out.proc == wide_proc));
    /* On a miss these fields are not observed, and are encoded as zero. */
    field(" size=", found ? wide_out.size : 0);
    field(" style=", found ? wide_out.style : 0);
    field(" class_extra=", found ? (DWORD)wide_out.class_extra : 0);
    field(" window_extra=", found ? (DWORD)wide_out.window_extra : 0);
    field(" error=", error);
    put("\r\n");
}

static void cross_namespace(HANDLE instance) {
    unsigned short atom;
    BOOL found;
    DWORD error;
    register_w("cross_w_register", instance, cross_name, (DWORD)sizeof(wide_in), 0xc001);

    SetLastError(0xc002);
    found = GetClassInfoA(instance, cross_name_a, &ansi_out);
    error = GetLastError();
    put("cross_a_membership");
    field(" found=", (DWORD)(found != FALSE));
    field(" owner=", (DWORD)(found && ansi_out.owner == instance));
    field(" error=", error);
    put("\r\n");

    ansi_in.proc = ansi_proc;
    ansi_in.owner = instance;
    ansi_in.name = cross_name_a;
    SetLastError(0xc003);
    atom = RegisterClassA(&ansi_in);
    error = GetLastError();
    registration("cross_a_register", atom, error);

    query_w("cross_w_membership", instance, cross_name, 0xc004);
}

void entry(void) {
    const char *command = GetCommandLineA();
    DWORD n = length(command);
    HANDLE instance = GetModuleHandleW(NULL);
    if (n < 2 || command[n - 2] != ' ')
        ExitProcess(43);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (instance == NULL || out == NULL || out == INVALID_HANDLE_VALUE)
        ExitProcess(44);

    switch (command[n - 1]) {
        case 'w':
            register_w("wide_register", instance, folded_first, (DWORD)sizeof(wide_in), 0xde01);
            register_w("folded_register", instance, folded_repeat, (DWORD)sizeof(wide_in), 0xde02);
            query_w("wide_membership", instance, folded_repeat, 0xde03);
            break;
        case 's':
            register_w("short_register", instance, short_name, 44, 0xde04);
            query_w("short_membership", instance, short_name, 0xde05);
            break;
        case 'a':
            cross_namespace(instance);
            break;
        default:
            ExitProcess(43);
    }
    ExitProcess(42);
}
