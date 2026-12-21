/* 写像と見え方のゲスト (guest/filemap.c・guest/filemapfile.c・guest/filemap2.c) が共に使う宣言と書き出し。
 * アドレスとハンドルの数値は書かず、見え方の先頭との差と、真偽だけを書く。 */
#ifndef SAKE_GUEST_MAPVIEW_H
#define SAKE_GUEST_MAPVIEW_H

#include "sehseen.h"

typedef const void *LPCVOID;
IMPORT BOOL WINAPI SetEndOfFile(HANDLE file);

typedef struct {
    DWORD base;
    DWORD allocation;
    DWORD allocation_protect;
    DWORD size;
    DWORD state;
    DWORD protect;
    DWORD type;
} Info;

IMPORT DWORD WINAPI VirtualQuery(const void *address, Info *info, DWORD length);
IMPORT BOOL WINAPI VirtualProtect(LPVOID address, DWORD size, DWORD protect, DWORD *old);
IMPORT HANDLE WINAPI CreateFileMappingA(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, LPCSTR name);
IMPORT HANDLE WINAPI OpenFileMappingA(DWORD access, BOOL inherit, LPCSTR name);
IMPORT LPVOID WINAPI MapViewOfFile(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size);
IMPORT LPVOID WINAPI MapViewOfFileEx(HANDLE mapping, DWORD access, DWORD high, DWORD low, SIZE_T size, LPVOID base);
IMPORT BOOL WINAPI UnmapViewOfFile(LPCVOID base);
IMPORT BOOL WINAPI FlushViewOfFile(LPCVOID base, SIZE_T size);

#define MARK 1234u
#define PAGE 0x1000u
#define GRANULE 0x10000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READONLY 0x02u
#define PAGE_WRITECOPY 0x08u
#define PAGE_EXECUTE_READ 0x20u
#define PAGE_EXECUTE_READWRITE 0x40u
#define SEC_COMMIT 0x8000000u
#define SEC_RESERVE 0x4000000u
#define FILE_MAP_COPY 0x1u
#define FILE_MAP_WRITE 0x2u
#define FILE_MAP_READ 0x4u
#define FILE_MAP_ALL_ACCESS 0xF001Fu
#define FILE_MAP_EXECUTE 0x20u
#define FILE_BEGIN 0u
#define MEM_FREE 0x10000u

/* 書き込みの例外の数と、最後の記録。 */
static DWORD caught;
static DWORD seen_code;
static DWORD seen_info0;
static DWORD seen_info1;
static DWORD fault_base;
static volatile DWORD target;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    caught++;
    seen_code = record->code;
    seen_info0 = record->params > 0 ? record->info[0] : 0xFFFFFFFFu;
    seen_info1 = record->params > 1 ? record->info[1] - fault_base : 0xFFFFFFFFu;
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static inline void do_write(void) {
    *(volatile DWORD *)target = 0x5A5A5A5Au;
}

/* 書き込みを試して、例外を書く。 */
static inline void try_write(const char *name, DWORD base, DWORD offset) {
    Registration frame;
    DWORD escaped;
    caught = 0;
    seen_code = 0;
    seen_info0 = 0;
    seen_info1 = 0;
    fault_base = base;
    target = base + offset;
    escaped = attempt(&frame, on_fault, do_write);
    put(name);
    put(":\r\n");
    line("  escaped", escaped);
    line("  caught", caught);
    line("  code", seen_code);
    line("  info0", seen_info0);
    line("  info1", seen_info1);
}

static inline void query(const char *name, DWORD base, DWORD address) {
    Info info;
    DWORD ret;
    SetLastError(MARK);
    ret = VirtualQuery((const void *)address, &info, sizeof info);
    put(name);
    put(":\r\n");
    line("  ret", ret);
    line("  error", GetLastError());
    if (ret == 0) {
        return;
    }
    line("  base", info.base - base);
    /* 空き (MEM_FREE) の確保の先頭と大きさは、見え方が置かれた所で実行ごとに変わる。 */
    if (info.state != MEM_FREE) {
        line("  allocation", info.allocation - base);
    }
    line("  allocation_protect", info.allocation_protect);
    if (info.state != MEM_FREE) {
        line("  size", info.size);
    }
    line("  state", info.state);
    line("  protect", info.protect);
    line("  type", info.type);
}

/* CreateFileMappingA の答え: 成功か、最後のエラー。 */
static inline HANDLE create(const char *name, HANDLE file, DWORD protect, DWORD high, DWORD low, LPCSTR object) {
    HANDLE mapping;
    SetLastError(MARK);
    mapping = CreateFileMappingA(file, NULL, protect, high, low, object);
    put(name);
    put(":\r\n");
    line("  ok", mapping != NULL ? 1u : 0u);
    line("  error", GetLastError());
    return mapping;
}

/* MapViewOfFile の答え: 成功、揃い、最後のエラー。 */
static inline DWORD view(const char *name, HANDLE mapping, DWORD access, DWORD high, DWORD low, DWORD size) {
    DWORD base;
    SetLastError(MARK);
    base = (DWORD)MapViewOfFile(mapping, access, high, low, size);
    put(name);
    put(":\r\n");
    line("  ok", base != 0 ? 1u : 0u);
    line("  error", GetLastError());
    if (base != 0) {
        line("  aligned", base % GRANULE == 0 ? 1u : 0u);
    }
    return base;
}

static inline void unmap(const char *name, DWORD address) {
    BOOL ret;
    SetLastError(MARK);
    ret = UnmapViewOfFile((LPCVOID)address);
    put(name);
    put(":\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
}

static inline void close(const char *name, HANDLE handle) {
    BOOL ret;
    SetLastError(MARK);
    ret = CloseHandle(handle);
    put(name);
    put(":\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
}


#endif
