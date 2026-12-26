/*
 * モジュールの一覧の写し (kernel32 の CreateToolhelp32Snapshot の TH32CS_SNAPMODULE・Module32First(W)・Module32Next(W)) と、
 * Process32FirstW・Process32NextW。
 *
 * モジュールの番地と大きさは読み込みごとに違うので、GetModuleHandle とイメージの見出しとの比べた結果を書く。
 * 読み込まれているモジュールの数と並びは Windows の版で違うので、実行ファイルと kernel32.dll の項目だけを書く。
 * 各呼び出しの前に最後のエラーを 1234 にする。
 */
#include "out.h"

#define MARK 1234u
#define TH32CS_SNAPPROCESS 2u
#define TH32CS_SNAPMODULE 8u
#define FILL 0xCCu

typedef unsigned short WCHAR16;

typedef struct {
    DWORD size;
    DWORD module_id;
    DWORD process;
    DWORD global_usage;
    DWORD process_usage;
    unsigned char *base;
    DWORD image;
    unsigned char *handle;
    char name[256];
    char path[260];
} MODULE;

typedef struct {
    DWORD size;
    DWORD module_id;
    DWORD process;
    DWORD global_usage;
    DWORD process_usage;
    unsigned char *base;
    DWORD image;
    unsigned char *handle;
    WCHAR16 name[256];
    WCHAR16 path[260];
} MODULE_WIDE;

typedef struct {
    DWORD size;
    DWORD usage;
    DWORD process;
    DWORD heap;
    DWORD module;
    DWORD threads;
    DWORD parent;
    LONG priority;
    DWORD flags;
    WCHAR16 name[260];
} PROCESS_WIDE;

IMPORT HANDLE WINAPI CreateToolhelp32Snapshot(DWORD flags, DWORD process);
IMPORT BOOL WINAPI Module32First(HANDLE snapshot, MODULE *item);
IMPORT BOOL WINAPI Module32Next(HANDLE snapshot, MODULE *item);
IMPORT BOOL WINAPI Module32FirstW(HANDLE snapshot, MODULE_WIDE *item);
IMPORT BOOL WINAPI Module32NextW(HANDLE snapshot, MODULE_WIDE *item);
IMPORT BOOL WINAPI Process32FirstW(HANDLE snapshot, PROCESS_WIDE *item);
IMPORT BOOL WINAPI Process32NextW(HANDLE snapshot, PROCESS_WIDE *item);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT void *WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI LoadLibraryA(LPCSTR name);

static MODULE item;
static MODULE_WIDE wide;
static PROCESS_WIDE process;
static char path[260];

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void answer(const char *label, DWORD result) {
    DWORD error = GetLastError();
    put(label);
    put_value(" result", result);
    put_value(" error", error);
    put("\r\n");
}

static void fill(void *to, DWORD length, DWORD size) {
    DWORD i;
    for (i = 0; i < length; i++) {
        ((volatile unsigned char *)to)[i] = FILL;
    }
    *(DWORD *)to = size;
    SetLastError(MARK);
}

static void clear(void) {
    fill(&item, sizeof item, sizeof item);
}

static DWORD lower(DWORD unit) {
    return unit >= 'A' && unit <= 'Z' ? unit + ('a' - 'A') : unit;
}

static BOOL same(const char *left, const char *right) {
    DWORD i = 0;
    while (left[i] != 0 && lower((unsigned char)left[i]) == lower((unsigned char)right[i])) {
        i++;
    }
    return left[i] == 0 && right[i] == 0;
}

static BOOL equal(const char *left, const char *right) {
    DWORD i = 0;
    while (left[i] != 0 && left[i] == right[i]) {
        i++;
    }
    return left[i] == 0 && right[i] == 0;
}

static BOOL same_wide(const WCHAR16 *left, const char *right) {
    DWORD i = 0;
    while (left[i] != 0 && lower(left[i]) == lower((unsigned char)right[i])) {
        i++;
    }
    return left[i] == 0 && right[i] == 0;
}

static const char *file_of(const char *full) {
    DWORD i;
    DWORD start = 0;
    for (i = 0; full[i] != 0; i++) {
        if (full[i] == '\\') {
            start = i + 1;
        }
    }
    return &full[start];
}

/* PE の見出しの SizeOfImage。 */
static DWORD image_size(const unsigned char *base) {
    DWORD header = *(const DWORD *)(base + 0x3C);
    return *(const DWORD *)(base + header + 0x50);
}

/* 終わりの 0 の後のバイトが、全て書かれていないままなら 0、全て 0 なら 1、他は 2。 */
static DWORD after_end(const char *text, DWORD length) {
    DWORD i = 0;
    DWORD kept = 0;
    DWORD zeros = 0;
    DWORD rest;
    while (i < length && text[i] != 0) {
        i++;
    }
    rest = length - i - 1;
    for (i++; i < length; i++) {
        kept += (unsigned char)text[i] == FILL;
        zeros += text[i] == 0;
    }
    return kept == rest ? 0 : zeros == rest ? 1 : 2;
}

/* 同じことを 16 ビットの並びで。 */
static DWORD after_end_wide(const WCHAR16 *text, DWORD length) {
    DWORD i = 0;
    DWORD kept = 0;
    DWORD zeros = 0;
    DWORD rest;
    while (i < length && text[i] != 0) {
        i++;
    }
    rest = length - i - 1;
    for (i++; i < length; i++) {
        kept += text[i] == 0xCCCC;
        zeros += text[i] == 0;
    }
    return kept == rest ? 0 : zeros == rest ? 1 : 2;
}

/* item の欄を、モジュール module (GetModuleHandle の答え) と比べて書く。 */
static void show(const char *label, unsigned char *module) {
    put(label);
    put("\r\n");
    line("  size", item.size);
    line("  module_id", item.module_id);
    line("  own.process", item.process == GetCurrentProcessId());
    line("  process.kept", item.process == 0xCCCCCCCCu);
    line("  global_usage", item.global_usage);
    line("  process_usage", item.process_usage);
    line("  base", item.base == module);
    line("  image", item.image == image_size(module));
    line("  handle", item.handle == module);
    GetModuleFileNameA(module, path, sizeof path);
    line("  path", same(item.path, path));
    line("  name", same(item.name, file_of(path)));
    line("  name.exact", equal(item.name, file_of(path)));
    line("  path.exact", equal(item.path, path));
    line("  name.after", after_end(item.name, sizeof item.name));
    line("  path.after", after_end(item.path, sizeof item.path));
}

/* base が module の項目を item に残し、見つけた数を返す。total は全ての項目の数。 */
static DWORD find(HANDLE snapshot, const unsigned char *module, DWORD *total) {
    static MODULE found_item;
    DWORD found = 0;
    DWORD i;
    BOOL more;
    *total = 0;
    clear();
    for (more = Module32First(snapshot, &item); more; more = Module32Next(snapshot, &item)) {
        (*total)++;
        if (item.base == module) {
            found++;
            for (i = 0; i < sizeof item; i++) {
                ((volatile unsigned char *)&found_item)[i] = ((const unsigned char *)&item)[i];
            }
        }
        clear();
    }
    for (i = 0; i < sizeof item; i++) {
        ((volatile unsigned char *)&item)[i] = ((const unsigned char *)&found_item)[i];
    }
    return found;
}

/* before に無く after にある項目のうち module の他の、数の最小と最大。 */
static void brought(HANDLE before, HANDLE after, const unsigned char *module) {
    static unsigned char *known[512];
    DWORD count = 0;
    DWORD others = 0;
    DWORD least = 0xFFFFFFFFu;
    DWORD most = 0;
    DWORD i;
    BOOL more;
    clear();
    for (more = Module32First(before, &item); more && count < 512; more = Module32Next(before, &item)) {
        known[count++] = item.base;
        clear();
    }
    clear();
    for (more = Module32First(after, &item); more; more = Module32Next(after, &item)) {
        for (i = 0; i < count && known[i] != item.base; i++) {
        }
        if (i == count && item.base != module) {
            others++;
            least = item.process_usage < least ? item.process_usage : least;
            most = item.process_usage > most ? item.process_usage : most;
        }
        clear();
    }
    line("brought.others", others != 0);
    line("brought.least", least);
    line("brought.most", most);
}

static void sized(HANDLE snapshot, const char *label, DWORD size) {
    DWORD i;
    DWORD changed = 0;
    fill(&item, sizeof item, size);
    answer(label, (DWORD)Module32First(snapshot, &item));
    for (i = 4; i < sizeof item; i++) {
        changed += ((const unsigned char *)&item)[i] != FILL;
    }
    put_value("  size", item.size);
    put_value(" changed", changed != 0);
    put("\r\n");
}

static void created(const char *label, DWORD flags, DWORD id) {
    HANDLE snapshot;
    SetLastError(MARK);
    snapshot = CreateToolhelp32Snapshot(flags, id);
    answer(label, snapshot != INVALID_HANDLE_VALUE && snapshot != NULL);
    if (snapshot != INVALID_HANDLE_VALUE && snapshot != NULL) {
        CloseHandle(snapshot);
    }
}

static void modules(void) {
    HANDLE snapshot;
    HANDLE processes;
    unsigned char *self = (unsigned char *)GetModuleHandleA(NULL);
    unsigned char *kernel = (unsigned char *)GetModuleHandleA("kernel32.dll");
    DWORD total;
    DWORD again;
    BOOL more;
    void *loaded;

    SetLastError(MARK);
    snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    answer("create", snapshot != INVALID_HANDLE_VALUE && snapshot != NULL);
    clear();
    answer("first", (DWORD)Module32First(snapshot, &item));
    show("first.entry", self);
    line("self.found", find(snapshot, self, &total));
    line("total.over_two", total > 2);
    line("kernel.found", find(snapshot, kernel, &again));
    show("kernel.entry", kernel);
    put("kernel.path=");
    put(item.path);
    put("\r\n");
    put("kernel.name=");
    put(item.name);
    put("\r\n");
    line("ntdll.found", find(snapshot, (unsigned char *)GetModuleHandleA("ntdll.dll"), &again));
    put("ntdll.path=");
    put(item.path);
    put("\r\n");
    put("ntdll.name=");
    put(item.name);
    put("\r\n");

    clear();
    for (more = Module32First(snapshot, &item); more; more = Module32Next(snapshot, &item)) {
        clear();
    }
    answer("end", (DWORD)more);
    line("end.size", item.size);
    clear();
    answer("end.again", (DWORD)Module32Next(snapshot, &item));

    sized(snapshot, "size.zero", 0);
    sized(snapshot, "size.less", sizeof item - 1);
    sized(snapshot, "size.more", sizeof item + 4);

    /* 写しは作ったときのもの。 */
    loaded = LoadLibraryA("winmm.dll");
    find(snapshot, self, &again);
    line("frozen.total", again == total);
    line("frozen.winmm", find(snapshot, (unsigned char *)loaded, &again));
    processes = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    brought(snapshot, processes, (unsigned char *)loaded);
    CloseHandle(processes);

    clear();
    answer("fresh.next", (DWORD)Module32Next(snapshot, &item));
    CloseHandle(snapshot);

    snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, GetCurrentProcessId());
    line("own.id.self.found", find(snapshot, self, &again));
    line("own.id.winmm.found", find(snapshot, (unsigned char *)loaded, &again));
    show("winmm.entry", (unsigned char *)loaded);
    put("winmm.path=");
    put(item.path);
    put("\r\n");
    put("winmm.name=");
    put(item.name);
    put("\r\n");
    CloseHandle(snapshot);

    snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    line("ucrtbase.found", find(snapshot, (unsigned char *)GetModuleHandleA("ucrtbase.dll"), &again));
    put("ucrtbase.path=");
    put(item.path);
    put("\r\n");
    line("ucrtbase.usage", item.process_usage);
    CloseHandle(snapshot);

    /* 二度読み込んだ DLL の数。 */
    LoadLibraryA("winmm.dll");
    snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    line("twice.found", find(snapshot, (unsigned char *)loaded, &again));
    line("twice.global_usage", item.global_usage);
    line("twice.process_usage", item.process_usage);
    CloseHandle(snapshot);

    /* Next から始める。 */
    snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    clear();
    answer("next.first", (DWORD)Module32Next(snapshot, &item));
    line("next.first.self", item.base == self);

    /* 別の種類の写し。 */
    processes = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    clear();
    answer("process.snapshot", (DWORD)Module32First(processes, &item));
    fill(&process, sizeof process, sizeof process);
    answer("module.snapshot", (DWORD)Process32FirstW(snapshot, &process));
    CloseHandle(processes);
    clear();
    answer("invalid", (DWORD)Module32First(INVALID_HANDLE_VALUE, &item));
    CloseHandle(snapshot);

    created("create.no_process", TH32CS_SNAPMODULE, 0xDEAD0u);

    processes = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS | TH32CS_SNAPMODULE, 0);
    line("both.self", find(processes, self, &again));
    fill(&process, sizeof process, sizeof process);
    answer("both.process", (DWORD)Process32FirstW(processes, &process));
    line("both.process.id", process.process);
    CloseHandle(processes);
}

static void modules_wide(void) {
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPMODULE, 0);
    unsigned char *self = (unsigned char *)GetModuleHandleA(NULL);

    fill(&wide, sizeof wide, sizeof wide);
    answer("wide.first", (DWORD)Module32FirstW(snapshot, &wide));
    line("  size", wide.size);
    line("  module_id", wide.module_id);
    line("  base", wide.base == self);
    line("  image", wide.image == image_size(self));
    line("  handle", wide.handle == self);
    GetModuleFileNameA(NULL, path, sizeof path);
    line("  path", same_wide(wide.path, path));
    line("  name", same_wide(wide.name, file_of(path)));
    line("  own.process", wide.process == GetCurrentProcessId());
    line("  name.after", after_end_wide(wide.name, 256));
    line("  path.after", after_end_wide(wide.path, 260));
    fill(&wide, sizeof wide, sizeof wide);
    answer("wide.next", (DWORD)Module32NextW(snapshot, &wide));
    line("  size", wide.size);
    line("  own.process", wide.process == GetCurrentProcessId());
    line("  process.zero", wide.process == 0);
    line("  name.after", after_end_wide(wide.name, 256));
    fill(&wide, sizeof wide, sizeof wide - 1);
    answer("wide.size.less", (DWORD)Module32FirstW(snapshot, &wide));
    line("  size", wide.size);
    fill(&wide, sizeof wide, sizeof item);
    answer("wide.size.ansi", (DWORD)Module32FirstW(snapshot, &wide));
    CloseHandle(snapshot);
}

static void processes_wide(void) {
    HANDLE snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
    BOOL more;

    fill(&process, sizeof process, sizeof process);
    answer("process.first", (DWORD)Process32FirstW(snapshot, &process));
    line("  size", process.size);
    line("  id", process.process);
    line("  parent", process.parent);
    line("  name", same_wide(process.name, "[System Process]"));
    line("  name.after", after_end_wide(process.name, 260));
    fill(&process, sizeof process, sizeof process);
    answer("process.second", (DWORD)Process32NextW(snapshot, &process));
    line("  id", process.process);
    line("  name", same_wide(process.name, "System"));
    fill(&process, sizeof process, sizeof process - 1);
    answer("process.size.less", (DWORD)Process32FirstW(snapshot, &process));
    line("  size", process.size);
    for (;;) {
        fill(&process, sizeof process, sizeof process);
        more = Process32NextW(snapshot, &process);
        if (!more) {
            break;
        }
    }
    answer("process.end", (DWORD)more);
    CloseHandle(snapshot);
}

__declspec(noreturn) void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("toolmod: start\r\n");
    modules();
    modules_wide();
    processes_wide();
    ExitProcess(42);
}
