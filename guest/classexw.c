/* Projection of observed registration and same-encoding successful queries.
 * docs/api-evidence.toml keeps the native provenance. Additional argument
 * modes run only in Sake; no pointer values are put in the output. */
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
IMPORT BOOL WINAPI GetClassInfoA(HANDLE instance, LPCSTR name, struct AnsiClass *cls);
IMPORT BOOL WINAPI GetClassInfoExW(HANDLE instance, const Wide *name, struct WideClass *cls);
IMPORT BOOL WINAPI UnregisterClassA(LPCSTR name, HANDLE instance);
IMPORT HANDLE WINAPI CreateWindowExA(DWORD ex, LPCSTR name, LPCSTR title, DWORD style,
                                    int x, int y, int width, int height,
                                    HANDLE parent, HANDLE menu, HANDLE instance, LPVOID param);
IMPORT LONG WINAPI DefWindowProcA(HANDLE window, DWORD message, DWORD wp, LONG lp);

static const Wide folded_first[] = L"SakeObserveWideClass";
static const Wide folded_repeat[] = L"sakeobservewideclass";
static const Wide short_name[] = L"SakeObserveShortClass";
static const Wide cross_name[] = L"SakeObserveCrossClass";
static const char cross_name_a[] = "SakeObserveCrossClass";

static struct WideClass wide_in, wide_out;
static struct {
    DWORD before;
    struct WideClass cls;
    DWORD after;
} local_output;
static struct AnsiClass ansi_in, ansi_out;

static LONG WINAPI wide_proc(HANDLE window, DWORD message, DWORD wp, LONG lp) {
    (void)window; (void)message; (void)wp; (void)lp;
    ExitProcess(47); /* No W callback is expected during registration. */
    return 0;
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
    field(" size=", found ? wide_out.size : 0);
    field(" style=", found ? wide_out.style : 0);
    field(" class_extra=", found ? (DWORD)wide_out.class_extra : 0);
    field(" window_extra=", found ? (DWORD)wide_out.window_extra : 0);
    field(" error=", error);
    put("\r\n");
}

static void cross_namespace(HANDLE instance) {
    unsigned short atom;
    DWORD error;
    register_w("cross_w_register", instance, cross_name, (DWORD)sizeof(wide_in), 0xc001);

    ansi_in.proc = ansi_proc;
    ansi_in.owner = instance;
    ansi_in.name = cross_name_a;
    SetLastError(0xc003);
    atom = RegisterClassA(&ansi_in);
    error = GetLastError();
    registration("cross_a_register", atom, error);
    query_w("cross_w_membership", instance, cross_name, 0xc004);
}

/* A complete descriptor, including the fields outside the native scalar
 * projection. Validate Sake layout, original atom, and adjacent canaries. */
static void local_query(HANDLE instance, char mode) {
    struct WideClass *got = &local_output.cls;
    static const Wide asked[] = L"sakeobservecrossclass";
    unsigned short atom = 0;
    BOOL result;
    DWORD error;
    wide_in.size = (DWORD)sizeof(wide_in);
    wide_in.owner = instance;
    wide_in.name = cross_name;
    wide_in.proc = wide_proc;
    if (mode == 'j') {
        ansi_in.proc = ansi_proc;
        ansi_in.owner = instance;
        ansi_in.name = cross_name_a;
        atom = RegisterClassA(&ansi_in);
    } else {
        if (mode == 'f') wide_in.size = 44;
        atom = RegisterClassExW(&wide_in);
    }
    if (mode == 'f' ? atom || GetLastError() != 0x57 : !atom)
        ExitProcess(48);
    local_output.before = 0xaaaa1234;
    local_output.after = 0xbbbb2345;
    got->size = mode == 'k' ? 44 : (DWORD)sizeof(*got);
    got->style = 1;
    got->proc = ansi_proc;
    got->class_extra = 2;
    got->window_extra = 3;
    got->owner = &wide_in;
    got->icon = &wide_in;
    got->cursor = &wide_in;
    got->background = &wide_in;
    got->menu = cross_name;
    got->name = cross_name;
    got->small_icon = &wide_in;
    SetLastError(0xca01);
    result = GetClassInfoExW(mode == 'z' ? NULL : instance, mode == 'v' ? (const Wide *)(DWORD)atom : asked, got);
    error = GetLastError();
    if (mode != 'p' || result != atom || error != 0xca01 ||
        got->size != sizeof(*got) || got->style || got->proc != wide_proc ||
        got->class_extra || got->window_extra || got->owner != instance ||
        got->icon || got->cursor || got->background || got->menu ||
        got->name != asked || got->small_icon || local_output.before != 0xaaaa1234 || local_output.after != 0xbbbb2345)
        ExitProcess(49);
    ExitProcess(42);
}

/* Only invoked by the Sake test. No output from these modes is a native claim. */
static void local_check(HANDLE instance, char mode) {
    unsigned short atom;
    LPCSTR name;
    wide_in.size = (DWORD)sizeof(wide_in);
    wide_in.owner = instance;
    wide_in.name = cross_name;
    wide_in.proc = wide_proc;
    switch (mode) {
        case 'm':
            wide_in.size = 44;
            if (RegisterClassExW(&wide_in) || GetLastError() != 0x57)
                ExitProcess(45);
            wide_in.size = (DWORD)sizeof(wide_in);
            ExitProcess(RegisterClassExW(&wide_in) ? 42 : 46);
            return;
        case 'b': wide_in.name = L"bUtToN"; break;
        case 'e': wide_in.name = L""; break;
        case 'l': {
            static Wide too_long[257];
            DWORD i;
            for (i = 0; i < 256; ++i)
                too_long[i] = 'a';
            wide_in.name = too_long;
            break;
        }
        case 'x': wide_in.name = L"Sa\x016b"; break;
        case 'n': wide_in.owner = NULL; break;
        case 't': wide_in.size = 40; break;
        case 'i': wide_in.style = 0x60; break; /* CS_OWNDC | CS_CLASSDC */
    }
    atom = RegisterClassExW(&wide_in);
    if (!atom)
        ExitProcess(45);
    name = mode >= 'A' && mode <= 'Z' ? (LPCSTR)(DWORD)atom : "sakeobservecrossclass";
    switch (mode) {
        case 'q': case 'Q':
            GetClassInfoA(instance, name, &ansi_out);
            break;
        case 'c': case 'C':
            CreateWindowExA(0, name, "test", 0x80000000u, 1, 1, 16, 16, NULL, NULL, instance, NULL);
            break;
        case 'u': case 'U':
            UnregisterClassA(name, instance);
            break;
    }
    ExitProcess(46);
}

void entry(void) {
    const char *command = GetCommandLineA();
    DWORD n = length(command);
    char mode = n >= 2 && command[n - 2] == ' ' ? command[n - 1] : 0;
    HANDLE instance = GetModuleHandleW(NULL);
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    if (instance == NULL || out == NULL || out == INVALID_HANDLE_VALUE)
        ExitProcess(44);
    if (mode == 0 || mode == 'w') {
        register_w("wide_register", instance, folded_first, (DWORD)sizeof(wide_in), 0xde01);
        register_w("folded_register", instance, folded_repeat, (DWORD)sizeof(wide_in), 0xde02);
        query_w("wide_membership", instance, folded_repeat, 0xde03);
    }
    if (mode == 0 || mode == 's')
        register_w("short_register", instance, short_name, 44, 0xde04);
    if (mode == 0 || mode == 'a')
        cross_namespace(instance);
    switch (mode) {
        case 'p': case 'z': case 'v': case 'j': case 'f': case 'k':
            local_query(instance, mode);
            break;
        case 0: case 'w': case 's': case 'a':
            break;
        default:
            local_check(instance, mode);
            break;
    }
    ExitProcess(42);
}
