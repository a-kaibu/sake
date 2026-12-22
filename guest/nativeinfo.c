/*
 * GetNativeSystemInfo (kernel32)。体験版 c02c の Inno Setup の子 trial.tmp は GetProcAddress で GetNativeSystemInfo を引いて呼ぶ。
 * 64 ビットの Windows の 32 ビットのプロセス (WOW64) から見た、OS そのものの処理器の情報を、GetSystemInfo の答えと欄ごとに比べる。
 *
 * - native.*: GetNativeSystemInfo の欄 (CPU に依る欄は、guest/sysmisc.c と同じく GetSystemInfo・システムの親和性のマスクと
 *   比べた結果)。前を 0xCD で埋め、最後のエラーは呼ぶ前に 1234 にする。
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
IMPORT void WINAPI GetNativeSystemInfo(SYSTEM_INFO *info);
IMPORT BOOL WINAPI GetProcessAffinityMask(HANDLE process, DWORD *mask, DWORD *system);
IMPORT HANDLE WINAPI GetCurrentProcess(void);

#define MARK 1234u

static void fill(SYSTEM_INFO *info) {
    unsigned char *raw = (unsigned char *)info;
    DWORD i;
    for (i = 0; i < sizeof *info; i++) {
        raw[i] = 0xCD;
    }
}

void entry(void) {
    SYSTEM_INFO wow;
    SYSTEM_INFO native;
    DWORD process_mask = 0;
    DWORD system_mask = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("nativeinfo: start\r\n");
    fill(&wow);
    fill(&native);
    GetSystemInfo(&wow);
    SetLastError(MARK);
    GetNativeSystemInfo(&native);
    line("native.error", GetLastError());
    line("native.architecture", native.architecture);
    line("native.reserved", native.reserved);
    line("native.page_size", native.page_size);
    line("native.minimum", native.minimum);
    line("native.maximum", native.maximum);
    line("native.processor_type", native.processor_type);
    line("native.granularity", native.granularity);
    GetProcessAffinityMask(GetCurrentProcess(), &process_mask, &system_mask);
    line("native.active_mask_is_system_mask", native.active_mask == system_mask);
    line("native.processors_are_mask_bits", native.processors == wow.processors);
    line("native.level_is_wow_level", native.level == wow.level);
    line("native.revision_is_wow_revision", native.revision == wow.revision);
    put("nativeinfo: end\r\n");
    ExitProcess(42);
}
