/*
 * 系の DLL の関数の入口の機械語の縦断シナリオ。椎名里緒 (体験版 0b71) は起動の時に kernel32 の関数の入口の 8 バイトを読み、
 * ブレークポイント (0xCC) が無いことを確かめる。
 *
 * KERNELBASE へ移すだけの kernel32 の関数の入口 (mov edi,edi・push ebp・mov ebp,esp・pop ebp・jmp [番地] と 4 つの 0xCC) の、
 * 番地 (起動ごとに変わる) を除いたバイトと、番地の指す所が読めるか、入口のページの VirtualQuery の答えを書く。
 */
#include "out.h"
#include "user.h"

typedef struct {
    LPVOID base;
    LPVOID allocation_base;
    DWORD allocation_protect;
    SIZE_T region_size;
    DWORD state;
    DWORD protect;
    DWORD type;
} MEMORY_BASIC_INFORMATION;

IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);
IMPORT SIZE_T WINAPI VirtualQuery(const void *address, MEMORY_BASIC_INFORMATION *info, SIZE_T size);

static const char *const names[] = {"VirtualAlloc", "VirtualProtect", "GlobalAlloc", "LoadLibraryA", "MapViewOfFile", "lstrlenA"};

static DWORD word(const unsigned char *at) {
    return (DWORD)at[0] << 24 | (DWORD)at[1] << 16 | (DWORD)at[2] << 8 | at[3];
}

void entry(void) {
    HANDLE kernel = GetModuleHandleA("kernel32.dll");
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    for (i = 0; i < sizeof names / sizeof *names; i++) {
        const unsigned char *code = (const unsigned char *)GetProcAddress(kernel, names[i]);
        const unsigned char *target = *(const unsigned char *const *)(code + 8);
        MEMORY_BASIC_INFORMATION info;
        put(names[i]);
        put("\r\n");
        line("  first", word(code));
        line("  second", word(code + 4));
        line("  last", word(code + 12));
        VirtualQuery(target, &info, sizeof info);
        line("  target.state", info.state);
        VirtualQuery(code, &info, sizeof info);
        line("  state", info.state);
        line("  protect", info.protect);
        line("  type", info.type);
        line("  allocation_protect", info.allocation_protect);
    }
    ExitProcess(42);
}
