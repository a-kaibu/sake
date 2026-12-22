/*
 * 写像の書き出しのゲスト (kernel32 の FlushViewOfFile): 番地の指す確保の種類 (見え方・イメージ・スタック・ヒープ・VirtualAlloc の領域・空き) と、
 * 長さ 0 と範囲の終わりの組。続けて、CPU の割り当て (SetProcessAffinityMask) の引数とハンドルの誤りの順。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT LPVOID WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT BOOL WINAPI FlushViewOfFile(const void * view, SIZE_T size);
IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);
IMPORT BOOL WINAPI VirtualFree(LPVOID address, SIZE_T size, DWORD type);
IMPORT HANDLE WINAPI GetProcessHeap(void);
IMPORT LPVOID WINAPI HeapAlloc(HANDLE heap, DWORD flags, SIZE_T size);
IMPORT HANDLE WINAPI OpenProcess(DWORD access, BOOL inherit, DWORD id);
IMPORT DWORD WINAPI GetCurrentProcessId(void);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT BOOL WINAPI SetProcessAffinityMask(HANDLE process, DWORD mask);

#define SENTINEL 0x1234u

static const char in_image[] = "image";

static void answer(const char *name, BOOL value) {
    DWORD error = GetLastError();
    line(name, (DWORD)value);
    line(" error", error);
    SetLastError(SENTINEL);
}

/* 長さ 0・1・1 ページ・終わりを越える長さ。 */
static void sizes(const char *name, const void *at) {
    put(name);
    put("\r\n");
    SetLastError(SENTINEL);
    answer(" zero", FlushViewOfFile(at, 0));
    answer(" one", FlushViewOfFile(at, 1));
    answer(" page", FlushViewOfFile(at, 0x1000));
    answer(" over", FlushViewOfFile(at, 0x7000000));
    answer(" wrap", FlushViewOfFile(at, 0xFFFFFFFFu));
}

static void mapped(DWORD access, DWORD protect, const char *name) {
    HANDLE section = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, protect, 0, 0x3000, NULL);
    char *view = (char *)MapViewOfFile(section, access, 0, 0, 0);
    sizes(name, view);
    SetLastError(SENTINEL);
    answer(" middle.rest", FlushViewOfFile(view + 0x1800, 0x1800));
    answer(" middle.past", FlushViewOfFile(view + 0x1800, 0x1801));
    answer(" middle.zero", FlushViewOfFile(view + 0x1800, 0));
}

static void confined(const char *name, HANDLE process) {
    put(name);
    put("\r\n");
    SetLastError(SENTINEL);
    answer(" zero", SetProcessAffinityMask(process, 0));
    answer(" outside", SetProcessAffinityMask(process, 0x80000000u));
    answer(" more", SetProcessAffinityMask(process, 0x80000001u));
}

void entry(void) {
    char on_stack[4];
    char *block;
    HANDLE opened;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    mapped(2, 4, "view.write");
    mapped(4, 4, "view.read");
    mapped(1, 8, "view.copy");
    sizes("image", in_image);
    sizes("image.base", GetModuleHandleA(NULL));
    sizes("image.system", GetModuleHandleA("ntdll.dll"));
    sizes("stack", on_stack);
    sizes("heap", HeapAlloc(GetProcessHeap(), 0, 64));
    block = (char *)VirtualAlloc(NULL, 0x20000, 0x2000, 4);
    VirtualAlloc(block, 0x2000, 0x1000, 4);
    sizes("private.committed", block);
    sizes("private.reserved", block + 0x8000);
    VirtualFree(block, 0, 0x8000);
    sizes("free", block);
    sizes("null", NULL);
    sizes("kernel", (void *)0x80000000u);
    sizes("top", (void *)0xFFFFFFFFu);
    confined("affinity.null", NULL);
    confined("affinity.closed", (HANDLE)0x7770);
    opened = OpenProcess(0x400, FALSE, GetCurrentProcessId());
    confined("affinity.query", opened);
    opened = OpenProcess(0x200, FALSE, GetCurrentProcessId());
    confined("affinity.set", opened);
    ExitProcess(42);
}
