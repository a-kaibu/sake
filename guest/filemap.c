/*
 * 名前の付いた共有メモリとファイルの写像 (kernel32 の CreateFileMappingA・OpenFileMappingA・MapViewOfFile・
 * MapViewOfFileEx・UnmapViewOfFile・FlushViewOfFile) の縦断シナリオ:
 *
 * - ページファイルの写像 (INVALID_HANDLE_VALUE): 大きさ・保護の指定の受け方、名前の再利用
 *   (ERROR_ALREADY_EXISTS)、別の種類の名前との衝突、OpenFileMappingA。
 * - 見え方 (view): 64 KiB に揃った先頭、0 で埋まった中身、同じ写像の二つの見え方が同じ中身を共有する。
 *   FILE_MAP_COPY の見え方は書くまで共有し、書いたページだけ自分のものになる。VirtualQuery の見え方。
 * - 揃っていない位置・大きすぎる範囲・許されないアクセスの拒み方。読むだけの見え方への書き込みは例外。
 * - UnmapViewOfFile の二度目と途中のアドレス、ハンドルを閉じた後の見え方と名前。
 * - ファイルの写像: 中身の見え方、WriteFile との一貫性、見え方への書き込みと ReadFile、大きさを伸ばす写像、
 *   空のファイル、読むだけで開いたファイルへの書ける写像、FILE_MAP_COPY がファイルを変えないこと。
 *
 * アドレスとハンドルの数値は書かず、見え方の先頭との差と、真偽だけを書く。
 */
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

static void do_write(void) {
    *(volatile DWORD *)target = 0x5A5A5A5Au;
}

/* 書き込みを試して、例外を書く。 */
static void try_write(const char *name, DWORD base, DWORD offset) {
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

static void query(const char *name, DWORD base, DWORD address) {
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
static HANDLE create(const char *name, HANDLE file, DWORD protect, DWORD high, DWORD low, LPCSTR object) {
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
static DWORD view(const char *name, HANDLE mapping, DWORD access, DWORD high, DWORD low, DWORD size) {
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

static void unmap(const char *name, DWORD address) {
    BOOL ret;
    SetLastError(MARK);
    ret = UnmapViewOfFile((LPCVOID)address);
    put(name);
    put(":\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
}

static void close(const char *name, HANDLE handle) {
    BOOL ret;
    SetLastError(MARK);
    ret = CloseHandle(handle);
    put(name);
    put(":\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
}

/* ページファイルの写像の作り方。 */
static void creation(void) {
    HANDLE a;
    HANDLE b;
    HANDLE event;
    HANDLE opened;
    HANDLE h;
    a = create("create.rw", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0x10000, NULL);
    close("create.rw.close", a);
    h = create("create.zero", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.readonly", INVALID_HANDLE_VALUE, PAGE_READONLY, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.writecopy", INVALID_HANDLE_VALUE, PAGE_WRITECOPY, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.exec_rw", INVALID_HANDLE_VALUE, PAGE_EXECUTE_READWRITE, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.exec_read", INVALID_HANDLE_VALUE, PAGE_EXECUTE_READ, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.noaccess", INVALID_HANDLE_VALUE, PAGE_NOACCESS, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.zero_protect", INVALID_HANDLE_VALUE, 0, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.commit", INVALID_HANDLE_VALUE, PAGE_READWRITE | SEC_COMMIT, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.unaligned", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0x1001, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("create.null_file", NULL, PAGE_READWRITE, 0, 0x1000, NULL);
    if (h != NULL) CloseHandle(h);

    a = create("named.first", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0x2000, "sake_filemap_a");
    b = create("named.again", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0x8000, "sake_filemap_a");
    line("named.again.distinct", a != b ? 1u : 0u);
    h = create("named.again_readonly", INVALID_HANDLE_VALUE, PAGE_READONLY, 0, 0x1000, "sake_filemap_a");
    if (h != NULL) CloseHandle(h);
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_ALL_ACCESS, FALSE, "sake_filemap_a");
    line("named.open.ok", opened != NULL ? 1u : 0u);
    line("named.open.error", GetLastError());
    {
        DWORD va = (DWORD)MapViewOfFile(a, FILE_MAP_WRITE, 0, 0, 0);
        DWORD vb = (DWORD)MapViewOfFile(b, FILE_MAP_READ, 0, 0, 0);
        DWORD vo = (DWORD)MapViewOfFile(opened, FILE_MAP_READ, 0, 0, 0);
        Info info;
        *(volatile DWORD *)(va + 0x1004) = 0x11223344u;
        line("named.shared.b", *(volatile DWORD *)(vb + 0x1004));
        line("named.shared.opened", *(volatile DWORD *)(vo + 0x1004));
        VirtualQuery((const void *)vb, &info, sizeof info);
        line("named.again.view_size", info.size);
        UnmapViewOfFile((LPCVOID)va);
        UnmapViewOfFile((LPCVOID)vb);
        UnmapViewOfFile((LPCVOID)vo);
    }
    CloseHandle(opened);
    CloseHandle(b);
    CloseHandle(a);
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_READ, FALSE, "sake_filemap_a");
    line("named.gone.ok", opened != NULL ? 1u : 0u);
    line("named.gone.error", GetLastError());
    if (opened != NULL) CloseHandle(opened);

    event = CreateEventA(NULL, TRUE, FALSE, "sake_filemap_event");
    h = create("named.event_clash", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0x1000, "sake_filemap_event");
    if (h != NULL) CloseHandle(h);
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_READ, FALSE, "sake_filemap_event");
    line("named.open_event.ok", opened != NULL ? 1u : 0u);
    line("named.open_event.error", GetLastError());
    if (opened != NULL) CloseHandle(opened);
    CloseHandle(event);
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_READ, FALSE, NULL);
    line("named.open_null.ok", opened != NULL ? 1u : 0u);
    line("named.open_null.error", GetLastError());
}

/* 見え方の作り方と見え方。 */
static void views(void) {
    HANDLE mapping = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x21000, NULL);
    HANDLE readonly = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READONLY, 0, 0x2000, NULL);
    HANDLE copy = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_WRITECOPY, 0, 0x2000, NULL);
    DWORD v1;
    DWORD v2;
    DWORD vc;
    DWORD v;
    DWORD sum = 0;
    DWORD i;
    DWORD old;
    BOOL ret;

    v1 = view("view.write", mapping, FILE_MAP_WRITE, 0, 0, 0);
    for (i = 0; i < 0x21000; i += 4) {
        sum |= *(volatile DWORD *)(v1 + i);
    }
    line("view.write.zero", sum == 0 ? 1u : 0u);
    query("view.write.query", v1, v1);
    query("view.write.query_last", v1, v1 + 0x20FFF);
    query("view.write.query_after", v1, v1 + 0x21000);
    v2 = view("view.read", mapping, FILE_MAP_READ, 0, 0, 0x1000);
    line("view.distinct", v1 != v2 ? 1u : 0u);
    *(volatile DWORD *)(v1 + 0x10) = 0xCAFEF00Du;
    line("view.read.sees_write", *(volatile DWORD *)(v2 + 0x10));
    query("view.read.query", v2, v2);
    try_write("view.read.write", v2, 0x20);
    vc = view("view.copy", mapping, FILE_MAP_COPY, 0, 0, 0x2000);
    query("view.copy.query", vc, vc);
    line("view.copy.before", *(volatile DWORD *)(vc + 0x10));
    *(volatile DWORD *)(vc + 0x10) = 0x0BADBEEFu;
    line("view.copy.after", *(volatile DWORD *)(vc + 0x10));
    line("view.copy.original", *(volatile DWORD *)(v1 + 0x10));
    query("view.copy.query_written", vc, vc);
    query("view.copy.query_second", vc, vc + 0x1000);
    *(volatile DWORD *)(v1 + 0x1010) = 0x77777777u;
    line("view.copy.second_shared", *(volatile DWORD *)(vc + 0x1010));
    *(volatile DWORD *)(v1 + 0x14) = 0x66666666u;
    line("view.copy.first_private", *(volatile DWORD *)(vc + 0x14));

    v = view("view.offset", mapping, FILE_MAP_READ, 0, 0x10000, 0);
    if (v != 0) {
        line("view.offset.value", *(volatile DWORD *)(v + 0x10));
        query("view.offset.query", v, v);
        UnmapViewOfFile((LPCVOID)v);
    }
    *(volatile DWORD *)(v1 + 0x10010) = 0x12121212u;
    v = view("view.offset_page", mapping, FILE_MAP_READ, 0, 0x1000, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("view.offset_end", mapping, FILE_MAP_READ, 0, 0x20000, 0);
    if (v != 0) {
        query("view.offset_end.query", v, v);
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("view.offset_past", mapping, FILE_MAP_READ, 0, 0x30000, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("view.too_long", mapping, FILE_MAP_READ, 0, 0, 0x22000);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("view.odd_size", mapping, FILE_MAP_READ, 0, 0, 0x1234);
    if (v != 0) {
        query("view.odd_size.query", v, v);
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("view.zero_access", mapping, 0, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("view.execute", mapping, FILE_MAP_READ | FILE_MAP_EXECUTE, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("view.null_handle", NULL, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);

    v = view("readonly.write", readonly, FILE_MAP_WRITE, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("readonly.copy", readonly, FILE_MAP_COPY, 0, 0, 0);
    if (v != 0) {
        query("readonly.copy.query", v, v);
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("readonly.read", readonly, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        query("readonly.read.query", v, v);
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("writecopy.write", copy, FILE_MAP_WRITE, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("writecopy.copy", copy, FILE_MAP_COPY, 0, 0, 0);
    if (v != 0) {
        query("writecopy.copy.query", v, v);
        UnmapViewOfFile((LPCVOID)v);
    }

    SetLastError(MARK);
    ret = VirtualProtect((LPVOID)v1, PAGE, PAGE_READONLY, &old);
    put("view.protect_ro:\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
    line("  old", old);
    query("view.protect_ro.query", v1, v1);
    old = 0xEEEEEEEEu;
    SetLastError(MARK);
    ret = VirtualProtect((LPVOID)v1, PAGE, PAGE_EXECUTE_READWRITE, &old);
    put("view.protect_exec:\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
    line("  old", old);
    old = 0xEEEEEEEEu;
    SetLastError(MARK);
    ret = VirtualProtect((LPVOID)v1, PAGE, PAGE_WRITECOPY, &old);
    put("view.protect_writecopy:\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());
    line("  old", old);
    SetLastError(MARK);
    ret = VirtualFree((LPVOID)v1, 0, MEM_RELEASE);
    put("view.virtualfree:\r\n");
    line("  ret", (DWORD)ret);
    line("  error", GetLastError());

    unmap("unmap.middle", v1 + 0x1234);
    query("unmap.middle.query", v1, v1);
    unmap("unmap.again", v1);
    unmap("unmap.null", 0);
    unmap("unmap.private", (DWORD)VirtualAlloc(NULL, PAGE, MEM_COMMIT, PAGE_READWRITE));
    CloseHandle(mapping);
    line("closed.view_alive", *(volatile DWORD *)(v2 + 0x10));
    unmap("closed.unmap", v2);
    unmap("closed.unmap_copy", vc);
    CloseHandle(readonly);
    CloseHandle(copy);
}

/* 置く先を決めた見え方と、予約だけの写像。 */
static void placed(void) {
    HANDLE mapping = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x2000, NULL);
    HANDLE reserve;
    DWORD hole = (DWORD)VirtualAlloc(NULL, 0x20000, MEM_RESERVE, PAGE_READWRITE);
    DWORD v;
    VirtualFree((LPVOID)hole, 0, MEM_RELEASE);
    SetLastError(MARK);
    v = (DWORD)MapViewOfFileEx(mapping, FILE_MAP_WRITE, 0, 0, 0, (LPVOID)hole);
    put("placed.free:\r\n");
    line("  at_hole", v == hole ? 1u : 0u);
    line("  error", GetLastError());
    SetLastError(MARK);
    {
        DWORD again = (DWORD)MapViewOfFileEx(mapping, FILE_MAP_WRITE, 0, 0, 0, (LPVOID)hole);
        put("placed.busy:\r\n");
        line("  ok", again != 0 ? 1u : 0u);
        line("  error", GetLastError());
    }
    SetLastError(MARK);
    {
        DWORD odd = (DWORD)MapViewOfFileEx(mapping, FILE_MAP_WRITE, 0, 0, 0, (LPVOID)(hole + 0x11000));
        put("placed.unaligned:\r\n");
        line("  ok", odd != 0 ? 1u : 0u);
        line("  error", GetLastError());
        if (odd != 0) UnmapViewOfFile((LPCVOID)odd);
    }
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    CloseHandle(mapping);

    reserve = create("reserve.create", INVALID_HANDLE_VALUE, PAGE_READWRITE | SEC_RESERVE, 0, 0x3000, NULL);
    v = view("reserve.view", reserve, FILE_MAP_WRITE, 0, 0, 0);
    if (v != 0) {
        DWORD committed;
        query("reserve.view.query", v, v);
        try_write("reserve.write", v, 0);
        SetLastError(MARK);
        committed = (DWORD)VirtualAlloc((LPVOID)(v + 0x1000), PAGE, MEM_COMMIT, PAGE_READWRITE);
        put("reserve.commit:\r\n");
        line("  at", committed - v);
        line("  error", GetLastError());
        query("reserve.commit.query0", v, v);
        query("reserve.commit.query1", v, v + 0x1000);
        *(volatile DWORD *)(v + 0x1000) = 0x31313131u;
        {
            DWORD other = (DWORD)MapViewOfFile(reserve, FILE_MAP_READ, 0, 0, 0);
            query("reserve.other.query1", other, other + 0x1000);
            line("reserve.other.value", *(volatile DWORD *)(other + 0x1000));
            UnmapViewOfFile((LPCVOID)other);
        }
        UnmapViewOfFile((LPCVOID)v);
    }
    if (reserve != NULL) CloseHandle(reserve);
}

static HANDLE open_file(DWORD access, DWORD disposition) {
    return CreateFileA("filemap.tmp", access, FILE_SHARE_READ | FILE_SHARE_WRITE, NULL, disposition, 0x80u, NULL);
}

/* ファイルの写像。 */
static void files(void) {
    HANDLE file = open_file(GENERIC_READ | GENERIC_WRITE, CREATE_ALWAYS);
    HANDLE reader;
    HANDLE mapping;
    HANDLE h;
    DWORD written = 0;
    DWORD read = 0;
    DWORD word = 0;
    DWORD high = 0;
    DWORD v;
    DWORD vc;
    char text[16] = "ABCDEFGHIJKLMNO";

    h = create("file.empty", file, PAGE_READWRITE, 0, 0, NULL);
    if (h != NULL) CloseHandle(h);
    WriteFile(file, text, 16, &written, NULL);
    mapping = create("file.readonly", file, PAGE_READONLY, 0, 0, NULL);
    v = view("file.readonly.view", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        line("file.readonly.first", *(volatile DWORD *)v);
        line("file.readonly.tail", *(volatile DWORD *)(v + 16));
        line("file.readonly.page_end", *(volatile DWORD *)(v + 0xFFC));
        query("file.readonly.query", v, v);
        query("file.readonly.query_next", v, v + 0x1000);
        SetFilePointer(file, 4, NULL, FILE_BEGIN);
        word = 0x39393939u;
        WriteFile(file, &word, 4, &written, NULL);
        line("file.readonly.after_writefile", *(volatile DWORD *)(v + 4));
        SetFilePointer(file, 0, NULL, FILE_BEGIN);
        word = 0x41414141u;
        WriteFile(file, &word, 4, &written, NULL);
        line("file.readonly.after_writefile0", *(volatile DWORD *)v);
        try_write("file.readonly.write", v, 0);
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("file.readonly.write_view", mapping, FILE_MAP_WRITE, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    CloseHandle(mapping);

    mapping = create("file.readwrite", file, PAGE_READWRITE, 0, 0, NULL);
    v = view("file.readwrite.view", mapping, FILE_MAP_WRITE, 0, 0, 0);
    vc = view("file.readwrite.copy", mapping, FILE_MAP_COPY, 0, 0, 0);
    if (v != 0 && vc != 0) {
        *(volatile DWORD *)(v + 8) = 0x34333231u;
        SetFilePointer(file, 8, NULL, FILE_BEGIN);
        word = 0;
        ReadFile(file, &word, 4, &read, NULL);
        line("file.readwrite.readfile", word);
        line("file.readwrite.copy_sees", *(volatile DWORD *)(vc + 8));
        *(volatile DWORD *)(vc + 12) = 0x5A5A5A5Au;
        SetFilePointer(file, 12, NULL, FILE_BEGIN);
        word = 0;
        ReadFile(file, &word, 4, &read, NULL);
        line("file.readwrite.copy_not_in_file", word);
        line("file.readwrite.view_after_copy", *(volatile DWORD *)(v + 12));
        *(volatile DWORD *)(v + 0x20) = 0x61616161u;
        line("file.readwrite.size_after_tail_write", GetFileSize(file, &high));
        SetLastError(MARK);
        line("file.readwrite.flush", (DWORD)FlushViewOfFile((LPCVOID)v, 0));
        line("file.readwrite.flush.error", GetLastError());
        UnmapViewOfFile((LPCVOID)vc);
        UnmapViewOfFile((LPCVOID)v);
    }
    CloseHandle(mapping);

    mapping = create("file.grow", file, PAGE_READWRITE, 0, 0x3000, NULL);
    line("file.grow.size", GetFileSize(file, &high));
    v = view("file.grow.view", mapping, FILE_MAP_WRITE, 0, 0, 0);
    if (v != 0) {
        query("file.grow.query", v, v);
        line("file.grow.tail", *(volatile DWORD *)(v + 0x2FFC));
        *(volatile DWORD *)(v + 0x2FFC) = 0x7A7A7A7Au;
        UnmapViewOfFile((LPCVOID)v);
    }
    CloseHandle(mapping);
    SetFilePointer(file, 0x2FFC, NULL, FILE_BEGIN);
    word = 0;
    ReadFile(file, &word, 4, &read, NULL);
    line("file.grow.readfile_tail", word);
    h = create("file.too_small_readonly", file, PAGE_READONLY, 0, 0x5000, NULL);
    if (h != NULL) CloseHandle(h);
    line("file.too_small_readonly.size", GetFileSize(file, &high));
    CloseHandle(file);

    reader = open_file(GENERIC_READ, OPEN_EXISTING);
    h = create("reader.readwrite", reader, PAGE_READWRITE, 0, 0, NULL);
    if (h != NULL) CloseHandle(h);
    h = create("reader.writecopy", reader, PAGE_WRITECOPY, 0, 0, NULL);
    if (h != NULL) {
        v = view("reader.writecopy.view", h, FILE_MAP_COPY, 0, 0, 0);
        if (v != 0) {
            query("reader.writecopy.query", v, v);
            *(volatile DWORD *)v = 0x51515151u;
            line("reader.writecopy.private", *(volatile DWORD *)v);
            UnmapViewOfFile((LPCVOID)v);
        }
        CloseHandle(h);
    }
    SetFilePointer(reader, 0, NULL, FILE_BEGIN);
    word = 0;
    ReadFile(reader, &word, 4, &read, NULL);
    line("reader.file_unchanged", word);
    mapping = create("reader.readonly", reader, PAGE_READONLY, 0, 0, NULL);
    CloseHandle(reader);
    v = view("reader.after_close", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        line("reader.after_close.first", *(volatile DWORD *)v);
        SetLastError(MARK);
        file = open_file(GENERIC_READ | GENERIC_WRITE, OPEN_EXISTING);
        line("reader.reopen.ok", file != INVALID_HANDLE_VALUE ? 1u : 0u);
        line("reader.reopen.error", GetLastError());
        if (file != INVALID_HANDLE_VALUE) {
            SetLastError(MARK);
            line("reader.truncate.pointer", SetFilePointer(file, 0x10, NULL, FILE_BEGIN));
            SetLastError(MARK);
            line("reader.truncate.ret", (DWORD)SetEndOfFile(file));
            line("reader.truncate.error", GetLastError());
            CloseHandle(file);
        }
        UnmapViewOfFile((LPCVOID)v);
    }
    CloseHandle(mapping);
    SetLastError(MARK);
    line("file.delete", (DWORD)DeleteFileA("filemap.tmp"));
    line("file.delete.error", GetLastError());
}

void __cdecl entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    creation();
    views();
    placed();
    files();
    ExitProcess(42);
}
