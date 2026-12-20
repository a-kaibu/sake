/*
 * 起動で呼ばれる小さな kernel32 の関数の縦断シナリオ (GetSystemInfo・HeapSetInformation・
 * DisableThreadLibraryCalls・InitializeSListHead・
 * InitializeConditionVariable・AreFileApisANSI・IsValidCodePage)。
 *
 * - GetSystemInfo: 全ての欄。CPU に依る欄は CPUID と、プロセッサーの数とマスクは GetProcessAffinityMask の
 *   システムのマスクと比べた結果を書く。
 * - HeapSetInformation: プロセスのヒープと NULL に、種類 0 (互換の情報: 0・1・2・3)・1 (壊れたら終える)・
 *   3 (資源の最適化)・他の種類と、長さ・NULL の組み合わせ。
 * - DisableThreadLibraryCalls: 実行ファイル・kernel32・NULL・モジュールでない値。
 * - InitializeSListHead: 8 バイトに揃った頭と 4 バイトずれた頭 (前後のバイトと最後のエラー)。
 * - IsValidCodePage: よく使われるコードページと無いコードページ。
 * - hint.*: 作った 2 バイトのファイル ("MZ") を FILE_FLAG_SEQUENTIAL_SCAN (0x08000000)・FILE_FLAG_RANDOM_ACCESS (0x10000000)・
 *   FILE_ATTRIBUTE_NORMAL と順に読む印を足した旗で開いた答え、最後のエラー、読んだ先頭の 2 バイト。
 * - IsValidLocale: よく使われる地域と無い地域の LCID_INSTALLED (1)・LCID_SUPPORTED (2)・0・3 の答えと最後のエラー。
 * - InitializeConditionVariable: 揃った変数と 1 バイトずれた変数。待つものの無い変数の WakeConditionVariable・
 *   WakeAllConditionVariable。現在のプロセスとスレッドの疑似ハンドルの CloseHandle。AreFileApisANSI の既定の答え。
 */
#include "out.h"

typedef struct {
    unsigned short architecture;
    unsigned short reserved;
    DWORD page_size;
    DWORD minimum;
    DWORD maximum;
    DWORD active_mask;
    DWORD processors;
    DWORD processor_type;
    DWORD granularity;
    unsigned short level;
    unsigned short revision;
} SYSTEM_INFO;

IMPORT void WINAPI GetSystemInfo(SYSTEM_INFO *info);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, DWORD *mask, DWORD *system);
IMPORT HANDLE WINAPI GetCurrentProcess(void);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT BOOL WINAPI HeapSetInformation(HANDLE heap, DWORD kind, void *info, DWORD length);
IMPORT BOOL WINAPI DisableThreadLibraryCalls(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(const char *name);
IMPORT void WINAPI InitializeSListHead(void *head);
IMPORT void WINAPI InitializeConditionVariable(void *variable);
IMPORT BOOL WINAPI AreFileApisANSI(void);
IMPORT BOOL WINAPI IsValidCodePage(DWORD page);
IMPORT BOOL WINAPI IsValidLocale(DWORD locale, DWORD flags);
IMPORT void WINAPI WakeConditionVariable(void *variable);
IMPORT void WINAPI WakeAllConditionVariable(void *variable);
IMPORT BOOL WINAPI CloseHandle(HANDLE handle);
IMPORT HANDLE WINAPI GetCurrentThread(void);

#define MARK 1234u

static void cpuid(DWORD leaf, DWORD out4[4]) {
    __asm__ volatile("cpuid" : "=a"(out4[0]), "=b"(out4[1]), "=c"(out4[2]), "=d"(out4[3]) : "a"(leaf), "c"(0));
}

static DWORD bits_set(DWORD mask) {
    DWORD count = 0;
    while (mask != 0) {
        count += mask & 1u;
        mask >>= 1;
    }
    return count;
}

static void system_info(void) {
    SYSTEM_INFO info;
    DWORD regs[4], family, model, stepping, process_mask = 0, system_mask = 0, i;
    unsigned char *raw = (unsigned char *)&info;
    for (i = 0; i < sizeof info; i++) {
        raw[i] = 0xCD;
    }
    SetLastError(MARK);
    GetSystemInfo(&info);
    line("info.error", GetLastError());
    line("info.architecture", info.architecture);
    line("info.reserved", info.reserved);
    line("info.page_size", info.page_size);
    line("info.minimum", info.minimum);
    line("info.maximum", info.maximum);
    line("info.processor_type", info.processor_type);
    line("info.granularity", info.granularity);
    GetProcessAffinityMask(GetCurrentProcess(), &process_mask, &system_mask);
    line("info.active_mask_is_system_mask", info.active_mask == system_mask);
    line("info.processors_are_mask_bits", info.processors == bits_set(info.active_mask));
    cpuid(1, regs);
    family = (regs[0] >> 8) & 0xFu;
    model = (regs[0] >> 4) & 0xFu;
    stepping = regs[0] & 0xFu;
    /* 拡張のモデルは元の系列 (拡張の系列を足す前) が 6 か 15 のときに足す (AMD の系列 0x19 は元の系列 15)。 */
    if (family == 6u || family == 0xFu) {
        model |= ((regs[0] >> 16) & 0xFu) << 4;
    }
    if (family == 0xFu) {
        family += (regs[0] >> 20) & 0xFFu;
    }
    line("info.level_is_family", info.level == family);
    line("info.revision_is_model_stepping", info.revision == ((model << 8) | stepping));
    if (info.revision != ((model << 8) | stepping)) {
        /* 合わない CPU では、その CPUID と Windows の値を書いて規則を測れるようにする (golden には無い行)。 */
        line("info.revision.cpuid1_eax", regs[0]);
        line("info.revision.windows", info.revision);
        line("info.level.windows", info.level);
    }
}

static void heap_set(const char *name, HANDLE heap, DWORD kind, void *info, DWORD length) {
    BOOL got;
    SetLastError(MARK);
    got = HeapSetInformation(heap, kind, info, length);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void heap_information(void) {
    HANDLE heap = GetProcessHeap();
    DWORD value;
    value = 2;
    heap_set("heap.compat_lfh", heap, 0, &value, sizeof value);
    value = 0;
    heap_set("heap.compat_standard", heap, 0, &value, sizeof value);
    value = 1;
    heap_set("heap.compat_lookaside", heap, 0, &value, sizeof value);
    value = 3;
    heap_set("heap.compat_three", heap, 0, &value, sizeof value);
    value = 2;
    heap_set("heap.compat_short", heap, 0, &value, 2);
    heap_set("heap.terminate", NULL, 1, NULL, 0);
    heap_set("heap.terminate_heap", heap, 1, NULL, 0);
    value = 1;
    heap_set("heap.terminate_info", NULL, 1, &value, sizeof value);
    heap_set("heap.optimize_null", NULL, 3, NULL, 0);
    heap_set("heap.kind_two", heap, 2, &value, sizeof value);
    heap_set("heap.kind_big", heap, 0x100, &value, sizeof value);
}

static void disable(const char *name, HANDLE module) {
    BOOL got;
    SetLastError(MARK);
    got = DisableThreadLibraryCalls(module);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* InitializeSListHead: 8 バイトに揃った所と 4 バイトずれた所の頭を、前後 4 バイトと共に 0xAB で埋めてから書く。 */
static void slist(void) {
    static unsigned char area[32];
    DWORD offsets[2];
    DWORD k;
    unsigned char *base = area;
    while (((DWORD)base & 7u) != 0) {
        base++;
    }
    offsets[0] = 8;
    offsets[1] = 12;
    for (k = 0; k < 2; k++) {
        DWORD i;
        DWORD *words = (DWORD *)(base + offsets[k] - 4);
        for (i = 0; i < 16; i++) {
            base[offsets[k] - 4 + i] = 0xABu;
        }
        SetLastError(0x1234u);
        InitializeSListHead(base + offsets[k]);
        put(k == 0 ? "slist.aligned" : "slist.off4");
        put(" before=");
        put_hex(words[0]);
        put(" head=");
        put_hex(words[1]);
        put(" ");
        put_hex(words[2]);
        put(" after=");
        put_hex(words[3]);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
}

/* InitializeConditionVariable: 4 バイトに揃った所と 1 バイトずれた所の変数を、前後 4 バイトと共に 0xAB で埋めてから書く。
 * AreFileApisANSI: 既定の答えと最後のエラー。 */
static void condition_and_file_apis(void) {
    static unsigned char area[32];
    DWORD offsets[2];
    DWORD k;
    unsigned char *base = area;
    while (((DWORD)base & 3u) != 0) {
        base++;
    }
    offsets[0] = 8;
    offsets[1] = 13;
    for (k = 0; k < 2; k++) {
        DWORD i;
        unsigned char *at = base + offsets[k];
        for (i = 0; i < 12; i++) {
            at[i - 4] = 0xABu;
        }
        SetLastError(0x1234u);
        InitializeConditionVariable(at);
        put(k == 0 ? "condvar.aligned" : "condvar.off1");
        put(" before=");
        put_hex((DWORD)at[-4] | ((DWORD)at[-3] << 8) | ((DWORD)at[-2] << 16) | ((DWORD)at[-1] << 24));
        put(" value=");
        put_hex((DWORD)at[0] | ((DWORD)at[1] << 8) | ((DWORD)at[2] << 16) | ((DWORD)at[3] << 24));
        put(" after=");
        put_hex((DWORD)at[4] | ((DWORD)at[5] << 8) | ((DWORD)at[6] << 16) | ((DWORD)at[7] << 24));
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
    {
        static DWORD variable;
        variable = 0;
        SetLastError(0x1234u);
        WakeConditionVariable(&variable);
        put("condvar.wake value=");
        put_hex(variable);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
        SetLastError(0x1234u);
        WakeAllConditionVariable(&variable);
        put("condvar.wake_all value=");
        put_hex(variable);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
    SetLastError(0x1234u);
    put("close.current_process=");
    put_hex((DWORD)CloseHandle(GetCurrentProcess()));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(0x1234u);
    put("close.current_thread=");
    put_hex((DWORD)CloseHandle(GetCurrentThread()));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    SetLastError(0x1234u);
    put("fileapis.ansi=");
    put_hex((DWORD)AreFileApisANSI());
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

/* IsValidCodePage: よく使われるコードページと、無いコードページの答えと最後のエラー。 */
static void code_pages(void) {
    static const DWORD PAGES[] = {0, 1, 2, 3, 37, 437, 850, 874, 932, 936, 949, 950, 1200, 1201, 1250, 1251, 1252,
                                 1253, 1254, 1255, 1256, 1257, 1258, 1361, 10000, 20127, 20932, 28591, 50220, 51932,
                                 54936, 65000, 65001, 65535, 12345};
    DWORD i;
    for (i = 0; i < sizeof(PAGES) / sizeof(PAGES[0]); i++) {
        BOOL got;
        SetLastError(0x1234u);
        got = IsValidCodePage(PAGES[i]);
        put("codepage.");
        put_hex(PAGES[i]);
        put("=");
        put_hex((DWORD)got);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
    }
}

/* IsValidLocale: よく使われる地域と無い地域の、旗ごとの答えと最後のエラー。 */
static void locales(void) {
    static const DWORD LCIDS[14] = {0x411, 0x409, 0x804, 0x412, 0x407, 0x400, 0x800, 0x7F, 0, 1, 0x11, 0x9999, 0x10411, 0x40411};
    static const DWORD FLAGS[4] = {1, 2, 0, 3};
    DWORD i;
    DWORD f;
    for (i = 0; i < 14; i++) {
        for (f = 0; f < 4; f++) {
            BOOL got;
            SetLastError(0x1234u);
            got = IsValidLocale(LCIDS[i], FLAGS[f]);
            put("locale.");
            put_hex(LCIDS[i]);
            put(".");
            put_hex(FLAGS[f]);
            put("=");
            put_hex((DWORD)got);
            put(" error=");
            put_hex(GetLastError());
            put("\r\n");
        }
    }
}

/* 読み方の手掛かりの旗 (FILE_FLAG_SEQUENTIAL_SCAN・FILE_FLAG_RANDOM_ACCESS) で、作ったファイルを開く。 */
static void hint_flags(void) {
    static const DWORD FLAGS[3] = {0x08000000u, 0x10000000u, 0x08000080u};
    static const char NAME[] = "sysmisc_hint.bin";
    HANDLE made;
    DWORD written = 0;
    DWORD i;
    made = CreateFileA(NAME, 0x40000000u, 0, NULL, 2, 0x80, NULL);
    WriteFile(made, "MZ", 2, &written, NULL);
    CloseHandle(made);
    for (i = 0; i < 3; i++) {
        HANDLE file;
        unsigned char head[2] = {0, 0};
        DWORD read = 0;
        SetLastError(0x1234u);
        file = CreateFileA(NAME, 0x80000000u, 3, NULL, 3, FLAGS[i], NULL);
        put("hint.");
        put_hex(FLAGS[i]);
        put(".opened=");
        put_hex(file != (HANDLE)0xFFFFFFFFu);
        put(" error=");
        put_hex(GetLastError());
        put("\r\n");
        if (file != (HANDLE)0xFFFFFFFFu) {
            ReadFile(file, head, 2, &read, NULL);
            put("hint.");
            put_hex(FLAGS[i]);
            put(".read=");
            put_hex(read);
            put(" head=");
            put_hex((DWORD)head[0] | ((DWORD)head[1] << 8));
            put("\r\n");
            CloseHandle(file);
        }
    }
    DeleteFileA(NAME);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("sysmisc: start\r\n");
    system_info();
    heap_information();
    disable("disable.exe", GetModuleHandleA(NULL));
    disable("disable.kernel32", GetModuleHandleA("kernel32.dll"));
    disable("disable.null", NULL);
    disable("disable.bogus", (HANDLE)0x12340000u);
    slist();
    condition_and_file_apis();
    code_pages();
    locales();
    hint_flags();
    put("sysmisc: end\r\n");
    ExitProcess(42);
}
