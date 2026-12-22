/*
 * アドレスの全体を VirtualQuery で端から辿る縦断シナリオ (体験版 35b2 の mono.dll の Boehm GC は、起動の時に
 * 0x10000 から最後のアドレスまで、答えの長さだけ進みながら全ての領域を問う)。
 *
 * - 領域の種類ごとの状態・権限・確保の時の権限・種類: ヒープの小さい塊と 1 MiB の塊、GetEnvironmentStringsA と W の写し、
 *   スレッドごとの記憶域、TEB と PEB、カーネルと共有するページ、CreateDIBSection の画素、GlobalAlloc の塊の CreateStreamOnHGlobal の流れ、
 *   kernel32 の頭のページと関数。
 * - 実行ファイルの書けるページ: 再配置で書き換わるページと書き換わらないページの、読む前・読んだ後・書いた後。
 * - 端から辿ったときの、並びの隙間の無さと欄の組み合わせと、終わりのアドレス。
 *
 * アドレスそのものは書かず、問うたアドレスとの関係だけを書く。
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} Info;

typedef struct {
    DWORD start;
    DWORD end;
    DWORD index;
    DWORD callbacks;
    DWORD zero_fill;
    DWORD characteristics;
} TLS_DIRECTORY;

IMPORT DWORD WINAPI VirtualQuery(const void *address, Info *info, DWORD length);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, DWORD size);
IMPORT HANDLE WINAPI GlobalAlloc(DWORD flags, DWORD size);
IMPORT char *WINAPI GetEnvironmentStringsA(void);
IMPORT unsigned short *WINAPI GetEnvironmentStringsW(void);
IMPORT void *WINAPI CreateDIBSection(void *dc, const void *info, DWORD usage, void **bits, HANDLE section, DWORD offset);
IMPORT long WINAPI CreateStreamOnHGlobal(HANDLE global, BOOL release, void **stream);

#define MARK 1234u
#define GMEM_MOVEABLE 0x0002u
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define MEM_FREE 0x10000u
#define MEM_PRIVATE 0x20000u
#define MEM_MAPPED 0x40000u
#define MEM_IMAGE 0x1000000u

DWORD _tls_index = 0;
__asm__(".globl __tls_array\n.set __tls_array, 44");
__attribute__((section(".tls"))) char _tls_start = 0;
__attribute__((section(".tls$ZZZ"))) char _tls_end = 0;
static __declspec(thread) DWORD own = 0x1234u;
__attribute__((section(".rdata$T"), used)) const TLS_DIRECTORY _tls_used = {(DWORD)&_tls_start, (DWORD)&_tls_end, (DWORD)&_tls_index, 0, 0, 0};

/* 再配置で書き換わるページと、書き換わらないページ (それぞれ前後のページと分ける)。 */
static const DWORD target = 0;
static __attribute__((aligned(4096))) const DWORD *volatile moved[2048] = {&target, [1024] = &target};
static __attribute__((aligned(4096))) volatile DWORD fixed[2048] = {1, [1024] = 2};
static __attribute__((aligned(4096))) volatile DWORD after[1024] = {3};

static void item(const char *what, DWORD value) {
    put(" ");
    put(what);
    put("=");
    put_hex(value);
}

/* `address` の答え。先頭が問うたページか、確保の先頭が問うたアドレス以下か、確保の先頭が 64 KiB の境かも書く。 */
static Info region(const char *name, DWORD address) {
    Info info = {0, 0, 0, 0, 0, 0, 0};
    DWORD got;
    DWORD error;
    SetLastError(MARK);
    got = VirtualQuery((const void *)address, &info, sizeof info);
    error = GetLastError();
    put(name);
    put(":");
    item("ret", got);
    item("error", error);
    item("page", (DWORD)(info.base == (address & ~0xFFFu)));
    item("inside", (DWORD)(info.allocation <= info.base));
    item("aligned", info.allocation & 0xFFFFu);
    item("made", info.allocation_protect);
    item("state", info.state);
    item("protect", info.protect);
    item("type", info.type);
    put("\r\n");
    return info;
}

static void heaps(void) {
    HANDLE heap = GetProcessHeap();
    DWORD small = (DWORD)HeapAlloc(heap, 0, 64);
    DWORD big = (DWORD)HeapAlloc(heap, 0, 0x100000);
    Info info = region("heap.small", small);
    line("heap.small.covers", (DWORD)(info.base + info.size >= small + 64));
    info = region("heap.big", big);
    line("heap.big.covers", (DWORD)(info.base + info.size >= big + 0x100000));
    region("heap.big.last", big + 0xFFFFF);
    region("environment.a", (DWORD)GetEnvironmentStringsA());
    region("environment.w", (DWORD)GetEnvironmentStringsW());
}

static void process(void) {
    DWORD teb;
    DWORD peb;
    DWORD array;
    Info info;
    __asm__ volatile("movl %%fs:0x18, %0" : "=r"(teb));
    __asm__ volatile("movl %%fs:0x30, %0" : "=r"(peb));
    __asm__ volatile("movl %%fs:0x2C, %0" : "=r"(array));
    own++;
    region("teb", teb);
    region("peb", peb);
    region("tls.array", array);
    region("tls.own", (DWORD)&own);
    info = region("shared", 0x7FFE0000u);
    line("shared.allocation", info.allocation);
    line("shared.size", info.size);
}

static void objects(void) {
    DWORD header[11] = {40, 64, 64, 1 | 32u << 16, 0, 0, 0, 0, 0, 0, 0};
    void *pixels = NULL;
    void *stream = NULL;
    Info info;
    line("dib.made", (DWORD)(CreateDIBSection(NULL, header, 0, &pixels, NULL, 0) != NULL));
    info = region("dib", (DWORD)pixels);
    line("dib.offset", (DWORD)pixels - info.allocation);
    line("dib.size", info.size);
    line("stream.made", (DWORD)CreateStreamOnHGlobal(GlobalAlloc(GMEM_MOVEABLE, 64), TRUE, &stream));
    region("stream", (DWORD)stream);
}

static void images(void) {
    DWORD kernel = (DWORD)GetModuleHandleA("kernel32.dll");
    DWORD module = (DWORD)GetModuleHandleA(NULL);
    Info info = region("kernel32.header", kernel);
    line("kernel32.allocation", info.allocation - kernel);
    region("kernel32.function", (DWORD)GetProcAddress((HANDLE)kernel, "GetTickCount"));
    line("moved.near", (DWORD)((DWORD)moved - module < 0x10000u));
    info = region("moved", (DWORD)&moved[0]);
    line("moved.size", info.size);
    line("moved.read", (DWORD)(moved[0] == &target));
    region("moved.after_read", (DWORD)&moved[0]);
    region("moved.second", (DWORD)&moved[1024]);
    moved[1] = &target;
    info = region("moved.written", (DWORD)&moved[0]);
    line("moved.written.size", info.size);
    region("moved.second_after", (DWORD)&moved[1024]);
    info = region("fixed", (DWORD)&fixed[0]);
    line("fixed.read", fixed[0]);
    region("fixed.after_read", (DWORD)&fixed[0]);
    fixed[1] = 5;
    info = region("fixed.written", (DWORD)&fixed[0]);
    line("fixed.written.size", info.size);
    region("fixed.second", (DWORD)&fixed[1024]);
    region("after", (DWORD)&after[0]);
}

/* 0 から、答えの長さだけ進みながら、断られるまで問う。 */
static void walk(DWORD first, const char *name) {
    DWORD at = first;
    DWORD count = 0;
    DWORD gaps = 0;
    DWORD odd = 0;
    DWORD mixed = 0;
    DWORD privates = 0;
    DWORD images = 0;
    DWORD writable = 0;
    DWORD last_allocation = 0;
    DWORD last_made = 0;
    DWORD last_type = 0;
    DWORD error;
    for (;;) {
        Info info;
        SetLastError(MARK);
        if (VirtualQuery((const void *)at, &info, sizeof info) != sizeof info) {
            error = GetLastError();
            break;
        }
        count++;
        gaps += (DWORD)(info.base != at || info.size == 0 || (info.size & 0xFFFu) != 0);
        if (info.state == MEM_FREE) {
            odd += (DWORD)(info.allocation != 0 || info.allocation_protect != 0 || info.protect != 1 || info.type != 0);
        } else {
            odd += (DWORD)(info.state != MEM_COMMIT && info.state != MEM_RESERVE);
            odd += (DWORD)((info.state == MEM_RESERVE) != (info.protect == 0));
            odd += (DWORD)(info.type != MEM_PRIVATE && info.type != MEM_MAPPED && info.type != MEM_IMAGE);
            odd += (DWORD)(info.allocation > info.base || info.allocation < last_allocation);
            if (info.allocation == last_allocation) {
                mixed += (DWORD)(info.type != last_type || info.allocation_protect != last_made);
            }
            privates += (DWORD)(info.type == MEM_PRIVATE);
            images += (DWORD)(info.type == MEM_IMAGE && info.allocation == info.base);
            writable += (DWORD)(info.state == MEM_COMMIT && info.protect == 4);
            last_allocation = info.allocation;
            last_made = info.allocation_protect;
            last_type = info.type;
        }
        at = info.base + info.size;
    }
    put(name);
    put(":");
    item("many", (DWORD)(count > 16));
    item("gaps", gaps);
    item("odd", odd);
    item("mixed", mixed);
    item("privates", (DWORD)(privates != 0));
    item("images", (DWORD)(images > 1));
    item("writable", (DWORD)(writable != 0));
    item("end", at);
    item("error", error);
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("vwalk: start\r\n");
    images();
    heaps();
    process();
    objects();
    walk(0, "walk.zero");
    walk(0x10000, "walk.first");
    region("low", 0xF000);
    put("vwalk: end\r\n");
    ExitProcess(42);
}
