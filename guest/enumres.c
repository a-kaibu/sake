/*
 * kernel32 の EnumResourceTypes・EnumResourceNames・EnumResourceLanguages の A・W 版と、FindResourceExA・FindResourceExW の
 * ゲスト。呼び返しが受け取るもの、戻り値と最後のエラー、呼び返しで止めたとき、言語を持たない資源と言語がいくつもある
 * 資源をどの言語で引くかを書く。資源は guest/enumres.rc で、内容は自分の言語の番号。
 */
#include "sehseen.h"

typedef BOOL(WINAPI *TypeProc)(HANDLE, const void *, DWORD);
typedef BOOL(WINAPI *NameProc)(HANDLE, const void *, const void *, DWORD);
typedef BOOL(WINAPI *LanguageProc)(HANDLE, const void *, const void *, DWORD, DWORD);

IMPORT BOOL WINAPI EnumResourceTypesA(HANDLE module, TypeProc proc, DWORD param);
IMPORT BOOL WINAPI EnumResourceTypesW(HANDLE module, TypeProc proc, DWORD param);
IMPORT BOOL WINAPI EnumResourceNamesA(HANDLE module, const void *type, NameProc proc, DWORD param);
IMPORT BOOL WINAPI EnumResourceNamesW(HANDLE module, const void *type, NameProc proc, DWORD param);
IMPORT BOOL WINAPI EnumResourceLanguagesA(HANDLE module, const void *type, const void *name, LanguageProc proc, DWORD param);
IMPORT BOOL WINAPI EnumResourceLanguagesW(HANDLE module, const void *type, const void *name, LanguageProc proc, DWORD param);
IMPORT HANDLE WINAPI FindResourceA(HANDLE module, const void *name, const void *type);
IMPORT HANDLE WINAPI FindResourceExA(HANDLE module, const void *type, const void *name, DWORD language);
IMPORT HANDLE WINAPI FindResourceExW(HANDLE module, const void *type, const void *name, DWORD language);
IMPORT HANDLE WINAPI LoadResource(HANDLE module, HANDLE resource);
IMPORT DWORD WINAPI SizeofResource(HANDLE module, HANDLE resource);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT DWORD WINAPI GetUserDefaultUILanguage(void);

#define MARK 1234u
#define ID(n) ((const void *)(DWORD)(n))
#define COUNT(list) (sizeof(list) / sizeof((list)[0]))

static HANDLE module;
static int wide;
/* この数の呼び返しで FALSE を返す。 */
static DWORD stop_at;
static DWORD made_calls;

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void put_id(const void *id) {
    char text[64];
    DWORD i;
    if ((DWORD)id < 0x10000u) {
        put_value(" #", (DWORD)id);
        return;
    }
    for (i = 0; i < sizeof text - 1; i++) {
        text[i] = wide ? (char)((const unsigned short *)id)[i] : ((const char *)id)[i];
        if (text[i] == 0) {
            break;
        }
    }
    text[sizeof text - 1] = 0;
    put(" [");
    put(text);
    put("]");
}

/* 呼び返しが残す最後のエラー (0 なら触れない)。 */
static DWORD left;

static BOOL next(HANDLE in, DWORD param) {
    put_value(" module", in == module);
    put_value(" param", param);
    put("\r\n");
    made_calls++;
    if (left != 0) {
        SetLastError(left);
    }
    return made_calls != stop_at;
}

static BOOL WINAPI type_seen(HANDLE in, const void *type, DWORD param) {
    put("  type");
    put_id(type);
    return next(in, param);
}

static BOOL WINAPI name_seen(HANDLE in, const void *type, const void *name, DWORD param) {
    put("  name");
    put_id(type);
    put_id(name);
    return next(in, param);
}

static BOOL WINAPI language_seen(HANDLE in, const void *type, const void *name, DWORD language, DWORD param) {
    put("  language");
    put_id(type);
    put_id(name);
    put_value(" ", language);
    return next(in, param);
}

static DWORD answered;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)dispatcher;
    (void)ctx;
    seen = *record;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

/* 0 で割る呼び返し。 */
static BOOL WINAPI dividing(HANDLE in, const void *type, DWORD param) {
    volatile DWORD zero = 0;
    (void)in;
    (void)type;
    return (BOOL)(param / zero);
}

/* エラーのある番号の例外を上げる呼び返し。 */
static BOOL WINAPI invalid(HANDLE in, const void *type, DWORD param) {
    (void)in;
    (void)type;
    (void)param;
    RaiseException(0xC0000008u, 0, 0, 0);
    return 1;
}

/* 読めない番地を読む呼び返し。 */
static BOOL WINAPI faulting(HANDLE in, const void *type, DWORD param) {
    (void)in;
    (void)type;
    return *(volatile BOOL *)(DWORD)(0x1000u + param);
}

/* 例外を上げる呼び返し。 */
static BOOL WINAPI raising(HANDLE in, const void *type, DWORD param) {
    (void)in;
    (void)type;
    RaiseException(0xE0000001u + param, 0, 0, 0);
    return 1;
}

static void touch_nothing(void) {
    (void)*(volatile DWORD *)0x10u;
}

/* 自分の中の例外を自分で受ける呼び返し。 */
static BOOL WINAPI catching(HANDLE in, const void *type, DWORD param) {
    Registration frame;
    (void)in;
    (void)type;
    (void)param;
    if (attempt(&frame, on_fault, touch_nothing) != 0) {
        made_calls++;
    }
    return 1;
}

static TypeProc tried;

static void try_types(void) {
    SetLastError(MARK);
    answered = (DWORD)EnumResourceTypesA(module, tried, 4);
}

static void guarded(const char *title, TypeProc proc) {
    Registration frame;
    DWORD error;
    tried = proc;
    put(title);
    if (attempt(&frame, on_fault, try_types) == 0) {
        error = GetLastError();
        put_value(" result", answered);
        put_value(" error", error);
    } else {
        put_value(" raised", seen.code);
        put_value(" at", seen.info[1]);
    }
    put("\r\n");
}

static void ended(BOOL result) {
    DWORD error = GetLastError();
    put_value("  result", (DWORD)result);
    put_value(" error", error);
    put("\r\n");
}

static void begin(const char *title, DWORD stop) {
    put(title);
    put(wide ? " W\r\n" : " A\r\n");
    made_calls = 0;
    stop_at = stop;
    SetLastError(MARK);
}

static void types(HANDLE in, DWORD stop) {
    begin("types", stop);
    ended((wide ? EnumResourceTypesW : EnumResourceTypesA)(in, type_seen, 7));
}

static void names(const char *title, HANDLE in, const void *type, DWORD stop) {
    begin(title, stop);
    ended((wide ? EnumResourceNamesW : EnumResourceNamesA)(in, type, name_seen, 8));
}

static void languages(const char *title, const void *type, const void *name, DWORD stop) {
    begin(title, stop);
    ended((wide ? EnumResourceLanguagesW : EnumResourceLanguagesA)(module, type, name, language_seen, 9));
}

static void put_found(HANDLE found) {
    DWORD error = GetLastError();
    if (found == NULL) {
        put_value(" null error", error);
    } else {
        const char *data = (const char *)LoadResource(module, found);
        char text[16];
        DWORD i, size = SizeofResource(module, found);
        for (i = 0; i < size && i < sizeof text - 1; i++) {
            text[i] = data[i];
        }
        text[i] = 0;
        put(" ");
        put(text);
        put_value(" error", error);
    }
}

static void found_all(const char *name) {
    static const DWORD LANGUAGES[] = {0, 0x400, 0x800, 0x409, 0x9, 0x809, 0x411, 0x11, 0x407, 0x40c};
    DWORD i;
    put("find ");
    put(name);
    SetLastError(MARK);
    put_found(FindResourceA(module, name, ID(10)));
    put("\r\n");
    for (i = 0; i < COUNT(LANGUAGES); i++) {
        put_value("  ex", LANGUAGES[i]);
        SetLastError(MARK);
        put_found(FindResourceExA(module, ID(10), name, LANGUAGES[i]));
        put("\r\n");
    }
}

void entry(void) {
    Registration later;
    static const unsigned short rc_type[] = {'#', '1', '0', 0};
    static const unsigned short sake_w[] = {'s', 'a', 'k', 'e', 't', 'y', 'p', 'e', 0};
    static const unsigned short multi_w[] = {'m', 'u', 'l', 't', 'i', 0};
    static const unsigned short none_w[] = {'N', 'O', 'N', 'E', 0};
    static const char *const MANY[] = {"MULTI", "NOEN", "DEEN", "GBJA", "ENJA", "DFJA", "SYSJA", "USGB", "EN9EN1", "DEEN0", "DEFR", "DE0DF", "DESYS", "DE0US", "EN9FR", "DEFRBE", "DEFR0", "FRDE", "DE0FR0", "NEDE"};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("enumres: start\r\n");
    module = GetModuleHandleA(NULL);
    put_value("ui", GetUserDefaultUILanguage());
    put("\r\n");
    for (wide = 0; wide < 2; wide++) {
        const void *saketype = wide ? (const void *)sake_w : (const void *)"saketype";
        const void *multi = wide ? (const void *)multi_w : (const void *)"multi";
        const void *none = wide ? (const void *)none_w : (const void *)"NONE";
        const void *hashed = wide ? (const void *)rc_type : (const void *)"#10";
        types(module, 0);
        types(NULL, 0);
        types(module, 2);
        names("names saketype", module, saketype, 0);
        names("names rcdata", NULL, ID(10), 0);
        names("names hashed", module, hashed, 2);
        names("names 300", module, ID(300), 0);
        names("names none", module, none, 0);
        names("names id-none", module, ID(999), 0);
        languages("languages multi", ID(10), multi, 0);
        languages("languages stop", ID(10), multi, 1);
        languages("languages saketype 5", saketype, ID(5), 0);
        languages("languages no-name", ID(10), none, 0);
        languages("languages no-type", none, multi, 0);
    }
    for (i = 0; i < COUNT(MANY); i++) {
        found_all(MANY[i]);
    }
    wide = 0;
    left = 55;
    types(module, 0);
    types(module, 1);
    names("names saketype", module, "saketype", 0);
    languages("languages saketype 5", "saketype", ID(5), 0);
    languages("languages stop", ID(10), "multi", 1);
    left = 0;
    types(module, 0);
    begin("types null-proc", 0);
    ended(EnumResourceTypesA(module, NULL, 7));
    begin("names null-proc", 0);
    ended(EnumResourceNamesA(module, "saketype", NULL, 7));
    begin("languages null-proc", 0);
    ended(EnumResourceLanguagesA(module, "saketype", ID(5), NULL, 7));
    guarded("types bad-proc", (TypeProc)0x1000u);
    guarded("types faulting-proc", faulting);
    guarded("types raising-proc", raising);
    guarded("types dividing-proc", dividing);
    guarded("types invalid-proc", invalid);
    made_calls = 0;
    guarded("types catching-proc", catching);
    put_value("  caught", made_calls);
    put("\r\n");
    put("after");
    if (attempt(&later, on_fault, touch_nothing) != 0) {
        put_value(" raised", seen.code);
    }
    put("\r\n");
    put("find no-name");
    SetLastError(MARK);
    put_found(FindResourceExA(module, ID(10), "NONE", 0x409));
    put("\r\nfind no-type");
    SetLastError(MARK);
    put_found(FindResourceExA(module, "NONE", "MULTI", 0x409));
    put("\r\nfind wide");
    SetLastError(MARK);
    put_found(FindResourceExW(module, ID(10), multi_w, 0x411));
    put("\r\n");
    put("enumres: end\r\n");
    ExitProcess(42);
}
