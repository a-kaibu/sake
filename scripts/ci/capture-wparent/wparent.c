/* Offline i386 observation fixture: ordinary hidden, unowned W window.
 * Each scope records callback entry order, even on reentry. No per-callback
 * output, raw handles, pointer values, message parameters or string data. */
typedef unsigned int DWORD;
typedef int BOOL;
typedef long LONG;
typedef unsigned short Wide;
typedef void *HANDLE;
#define WINAPI __stdcall
#define IMPORT __declspec(dllimport)
#define WM_CREATE 0x0001u
#define WM_NCCREATE 0x0081u
#define WS_POPUP 0x80000000u
#define CAP 48u
typedef LONG (WINAPI *Proc)(HANDLE, DWORD, DWORD, LONG);

struct Class {
    DWORD size, style;
    Proc proc;
    int class_extra, window_extra;
    HANDLE owner, icon, cursor, brush;
    const Wide *menu, *name;
    HANDLE small_icon;
};
struct Create {
    void *params;
    HANDLE instance, menu, parent;
    int h, w, y, x;
    LONG style;
    const Wide *title, *class_name;
    DWORD ex_style;
};
_Static_assert(sizeof(void *) == 4 && sizeof(LONG) == 4, "i386 only");
_Static_assert(sizeof(struct Class) == 48 && __builtin_offsetof(struct Class, owner) == 20, "WNDCLASSEXW");
_Static_assert(sizeof(struct Create) == 48 && __builtin_offsetof(struct Create, title) == 36 &&
               __builtin_offsetof(struct Create, ex_style) == 44, "CREATESTRUCTW");

IMPORT const char *WINAPI GetCommandLineA(void);
IMPORT HANDLE WINAPI GetModuleHandleW(const Wide *);
IMPORT HANDLE WINAPI GetStdHandle(DWORD);
IMPORT BOOL WINAPI WriteFile(HANDLE, const void *, DWORD, DWORD *, void *);
IMPORT void WINAPI SetLastError(DWORD);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT __declspec(noreturn) void WINAPI ExitProcess(DWORD);
IMPORT unsigned short WINAPI RegisterClassExW(const struct Class *);
IMPORT HANDLE WINAPI CreateWindowExW(DWORD, const Wide *, const Wide *, DWORD, int, int, int, int,
                                     HANDLE, HANDLE, HANDLE, void *);
IMPORT LONG WINAPI DefWindowProcW(HANDLE, DWORD, DWORD, LONG);
IMPORT BOOL WINAPI DestroyWindow(HANDLE);

static const Wide class_name[] = L"SakeOrdinaryParentObservation";
static const Wide title[] = { 'W', ' ', 0x03a9, 0 };
static DWORD cookie;
static struct Class cls;
static HANDLE out, instance;
static DWORD count, depth;
static BOOL active, overflow, decline;

struct Event {
    DWORD msg, nesting, called, nonzero, minus_one, create;
    DWORD title_eq, class_eq, class_atom, owner_eq, parent_null, menu_null, params_eq;
    DWORD x, y, w, h, style, ex;
};
static struct Event events[CAP];

static void put(const char *s) {
    DWORD len = 0, written = 0;
    while (s[len]) ++len;
    if (!WriteFile(out, s, len, &written, 0) || len != written) ExitProcess(46);
}

static void field(const char *key, DWORD x) {
    static const char dig[] = "0123456789abcdef";
    char s[11] = {'0', 'x'};
    unsigned i;
    for (i = 0; i < 8; ++i) s[9 - i] = dig[(x >> (i * 4)) & 15u];
    s[10] = 0;
    put(key);
    put(s);
}

static BOOL same(const Wide *a, const Wide *b, unsigned units) {
    unsigned i;
    if (((DWORD)a >> 16) == 0) return 0; /* NULL and MAKEINTATOM are not strings. */
    for (i = 0; i < units; ++i) if (a[i] != b[i]) return 0;
    return 1;
}

static void inspect(struct Event *e, const struct Create *s) {
    e->create = 1;
    e->title_eq = same(s->title, title, sizeof(title) / sizeof(*title));
    e->class_eq = same(s->class_name, class_name, sizeof(class_name) / sizeof(*class_name));
    e->class_atom = s->class_name && ((DWORD)s->class_name >> 16) == 0;
    e->owner_eq = s->instance == instance;
    e->parent_null = !s->parent;
    e->menu_null = !s->menu;
    e->params_eq = s->params == &cookie;
    e->x = (DWORD)s->x;
    e->y = (DWORD)s->y;
    e->w = (DWORD)s->w;
    e->h = (DWORD)s->h;
    e->style = (DWORD)s->style;
    e->ex = s->ex_style;
}

static LONG WINAPI proc(HANDLE window, DWORD msg, DWORD wp, LONG lp) {
    struct Event *e = 0;
    LONG result;
    BOOL call_default = !(active && decline && msg == WM_NCCREATE);
    if (active) {
        ++depth;
        if (count == CAP) {
            overflow = 1;
        } else {
            e = &events[count++]; /* Before calling default, not completion order. */
            e->msg = msg;
            e->nesting = depth;
            e->called = call_default;
            e->create = 0;
            if (lp && (msg == WM_NCCREATE || msg == WM_CREATE))
                inspect(e, (const struct Create *)lp);
        }
    }
    result = call_default ? DefWindowProcW(window, msg, wp, lp) : 0;
    if (e) {
        e->nonzero = result != 0;
        e->minus_one = result == -1;
    }
    if (active) --depth;
    return result;
}

static void begin(const char *phase, BOOL veto, DWORD marker) {
    put("P "); put(phase); put("\r\n");
    count = depth = 0;
    overflow = 0;
    decline = veto;
    active = 1;
    SetLastError(marker);
}

static void end(BOOL ok, DWORD error) {
    DWORD i;
    active = 0;
    for (i = 0; i < count; ++i) {
        const struct Event *e = &events[i];
        field("E msg=", e->msg); field(" depth=", e->nesting);
        field(" default=", e->called); field(" nonzero=", e->nonzero);
        field(" minus_one=", e->minus_one); field(" cs=", e->create); put("\r\n");
        if (e->create) {
            field("C title_eq=", e->title_eq); field(" class_eq=", e->class_eq);
            field(" class_atom=", e->class_atom); field(" owner_eq=", e->owner_eq);
            field(" parent_null=", e->parent_null); field(" menu_null=", e->menu_null);
            field(" params_eq=", e->params_eq);
            field(" x=", e->x); field(" y=", e->y); field(" w=", e->w); field(" h=", e->h);
            field(" style=", e->style); field(" ex=", e->ex); put("\r\n");
        }
    }
    field("R ok=", ok != 0); field(" error=", error);
    field(" events=", count); field(" overflow=", overflow != 0); put("\r\n");
    if (overflow || depth) ExitProcess(47); /* Do not use a clipped observation. */
}

static HANDLE create(const char *phase, BOOL veto, DWORD marker) {
    HANDLE window;
    DWORD error;
    begin(phase, veto, marker);
    window = CreateWindowExW(0, class_name, title, WS_POPUP, 7, 9, 96, 48, 0, 0, instance, &cookie);
    error = GetLastError();
    end(window != 0, error);
    return window;
}

static void cleanup(const char *phase, HANDLE window, DWORD marker) {
    BOOL ok;
    DWORD error;
    if (!window) return;
    begin(phase, 0, marker);
    ok = DestroyWindow(window);
    error = GetLastError();
    end(ok, error);
}

void entry(void) {
    const char *s = GetCommandLineA();
    DWORD n = 0, error;
    char mode = 'a';
    unsigned short atom = 0;
    while (s[n]) ++n;
    if (n >= 2 && s[n - 2] == ' ') mode = s[n - 1];
    if (mode != 'a' && mode != 'd') ExitProcess(45);
    out = GetStdHandle((DWORD)-11);
    if (!out || out == (HANDLE)-1) ExitProcess(46);
    put(mode == 'd' ? "M d\r\n" : "M a\r\n");
    SetLastError(0xca00);
    instance = GetModuleHandleW(0);
    if (instance) {
        cls.size = sizeof(cls);
        cls.proc = proc;
        cls.owner = instance;
        cls.name = class_name;
        SetLastError(0xca01);
        atom = RegisterClassExW(&cls);
    }
    error = GetLastError();
    field("S owner=", instance != 0); field(" registered=", atom != 0); field(" error=", error); put("\r\n");
    if (!atom) ExitProcess(44); /* Setup did not reach the lifecycle. */
    cleanup("destroy", create("create", mode == 'd', 0xca02), 0xca03);
    if (mode == 'd') cleanup("retry_destroy", create("retry", 0, 0xca04), 0xca05);
    put("Z\r\n");
    ExitProcess(42);
}
