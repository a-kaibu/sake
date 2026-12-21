/*
 * comctl32 の初期化を問うゲスト (InitCommonControls・InitCommonControlsEx)。InitCommonControls が最後の
 * エラーを変えるか、InitCommonControlsEx の大きさと種類 (ICC_* の一ビットずつと組み合わせ) の答えと最後の
 * エラーを書く。Windows 実機では comctl32 を import した時点でコモンコントロールの窓のクラスが登録済みで、
 * InitCommonControls の前後で変わらない (クラスの ATOM の値は環境で変わるので出力しない)。序数 17 の export が
 * InitCommonControls と同じ番地か (序数だけで import する体験版がある) も書く。
 */
#include "out.h"

typedef struct {
    DWORD size;
    DWORD classes;
} InitEx;

IMPORT void WINAPI InitCommonControls(void);
IMPORT BOOL WINAPI InitCommonControlsEx(const InitEx *init);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static void init_ex(const char *name, DWORD size, DWORD kinds) {
    InitEx init;
    BOOL got;
    init.size = size;
    init.classes = kinds;
    SetLastError(MARK);
    got = InitCommonControlsEx(&init);
    put(name);
    put(" returned=");
    put_hex((DWORD)got);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("commctl: start\r\n");
    line("module", GetModuleHandleA("comctl32.dll") != NULL);
    line("ordinal17_is_init_common_controls", GetProcAddress(GetModuleHandleA("comctl32.dll"), (LPCSTR)17) == GetProcAddress(GetModuleHandleA("comctl32.dll"), "InitCommonControls"));
    SetLastError(MARK);
    InitCommonControls();
    line("init.error", GetLastError());
    init_ex("ex.ok", 8, 0x000000FFu);
    init_ex("ex.all", 8, 0x0000FFFFu);
    init_ex("ex.unknown_bits", 8, 0x80000000u);
    init_ex("ex.zero_kinds", 8, 0);
    init_ex("ex.small", 4, 0x000000FFu);
    init_ex("ex.big", 16, 0x000000FFu);
    {
        DWORD bit;
        for (bit = 0; bit < 32; bit++) {
            char name[16] = "ex.bit00";
            name[6] = (char)('0' + bit / 10);
            name[7] = (char)('0' + bit % 10);
            init_ex(name, 8, 1u << bit);
        }
    }
    init_ex("ex.win95", 8, 0x000000FFu);
    init_ex("ex.standard", 8, 0x00004000u | 0x00000004u | 0x00000008u);
    put("commctl: end\r\n");
    ExitProcess(42);
}
