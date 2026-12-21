/*
 * 写像と見え方の第二の縦断シナリオ (kernel32 の CreateFileMappingA・OpenFileMappingA・MapViewOfFile・
 * MapViewOfFileEx・UnmapViewOfFile と、見え方への VirtualAlloc・VirtualProtect・VirtualFree):
 *
 * - アクセスの組 (0、FILE_MAP_ALL_ACCESS、READ|WRITE、COPY|WRITE、COPY|READ、EXECUTE との組) と、実行できる写像の
 *   見え方の権限。
 * - 開いたハンドルの権利が見え方を限るか。名前の付いた写像の、ハンドルを閉じて見え方だけが残る間の名前。
 * - 大きさの上位の語、SEC_IMAGE・SEC_NOCACHE・PAGE_GUARD の指定。
 * - SEC_RESERVE の見え方への確定 (読むだけの権限、予約だけ、全体、FILE_MAP_COPY の見え方)、確定を戻すこと、途中の
 *   アドレスからの UnmapViewOfFile。書くまでの写しのページの VirtualProtect。
 * - 二度目の CloseHandle、写像のハンドルを待つこと、予約した領域の中への MapViewOfFileEx。
 */
#include "mapview.h"

#define MEM_DECOMMIT 0x4000u
#define SEC_IMAGE 0x1000000u
#define SEC_NOCACHE 0x10000000u
#define PAGE_GUARD 0x100u

/* 見え方を作り、権限を問い、外す。 */
static void probe_view(const char *name, HANDLE mapping, DWORD access) {
    DWORD v = view(name, mapping, access, 0, 0, 0);
    if (v != 0) {
        char label[48];
        DWORD n = 0;
        DWORD i = 0;
        while (name[i] != 0 && n < 40) label[n++] = name[i++];
        label[n++] = '.';
        label[n++] = 'q';
        label[n] = 0;
        query(label, v, v);
        {
            Info info;
            VirtualQuery((const void *)v, &info, sizeof info);
            /* PAGE_NOACCESS の見え方は読まない。 */
            if (info.protect != PAGE_NOACCESS) {
                line("  first", *(volatile DWORD *)v);
            }
        }
        UnmapViewOfFile((LPCVOID)v);
    }
}

/* 作ってすぐ閉じる。 */
static void probe_create(const char *name, DWORD protect, DWORD high, DWORD low) {
    HANDLE h = create(name, INVALID_HANDLE_VALUE, protect, high, low, NULL);
    if (h != NULL) CloseHandle(h);
}

static void accesses(void) {
    HANDLE rw = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x1000, NULL);
    HANDLE xrw = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_EXECUTE_READWRITE, 0, 0x1000, NULL);
    HANDLE xr = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_EXECUTE_READ, 0, 0x1000, NULL);
    HANDLE wc = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_WRITECOPY, 0, 0x1000, NULL);
    probe_view("rw.zero", rw, 0);
    probe_view("rw.all", rw, FILE_MAP_ALL_ACCESS);
    probe_view("rw.read_write", rw, FILE_MAP_READ | FILE_MAP_WRITE);
    probe_view("rw.copy_write", rw, FILE_MAP_COPY | FILE_MAP_WRITE);
    probe_view("rw.copy_read", rw, FILE_MAP_COPY | FILE_MAP_READ);
    probe_view("xrw.read", xrw, FILE_MAP_READ);
    probe_view("xrw.write", xrw, FILE_MAP_WRITE);
    probe_view("xrw.read_execute", xrw, FILE_MAP_READ | FILE_MAP_EXECUTE);
    probe_view("xrw.write_execute", xrw, FILE_MAP_WRITE | FILE_MAP_EXECUTE);
    probe_view("xrw.copy", xrw, FILE_MAP_COPY);
    probe_view("xrw.copy_execute", xrw, FILE_MAP_COPY | FILE_MAP_EXECUTE);
    probe_view("xrw.all", xrw, FILE_MAP_ALL_ACCESS);
    probe_view("xr.read", xr, FILE_MAP_READ);
    probe_view("xr.read_execute", xr, FILE_MAP_READ | FILE_MAP_EXECUTE);
    probe_view("xr.write", xr, FILE_MAP_WRITE);
    probe_view("xr.copy", xr, FILE_MAP_COPY);
    probe_view("wc.read", wc, FILE_MAP_READ);
    probe_view("wc.all", wc, FILE_MAP_ALL_ACCESS);
    CloseHandle(rw);
    CloseHandle(xrw);
    CloseHandle(xr);
    CloseHandle(wc);
}

static void handles(void) {
    HANDLE a = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x1000, "sake_filemap2_a");
    HANDLE reader;
    HANDLE copier;
    HANDLE opened;
    DWORD v;
    DWORD waited;
    BOOL ret;
    SetLastError(MARK);
    reader = OpenFileMappingA(FILE_MAP_READ, FALSE, "sake_filemap2_a");
    line("open.read.ok", reader != NULL ? 1u : 0u);
    line("open.read.error", GetLastError());
    probe_view("open.read.view_write", reader, FILE_MAP_WRITE);
    probe_view("open.read.view_copy", reader, FILE_MAP_COPY);
    probe_view("open.read.view_read", reader, FILE_MAP_READ);
    SetLastError(MARK);
    copier = OpenFileMappingA(FILE_MAP_COPY, FALSE, "sake_filemap2_a");
    line("open.copy.ok", copier != NULL ? 1u : 0u);
    line("open.copy.error", GetLastError());
    if (copier != NULL) {
        probe_view("open.copy.view_copy", copier, FILE_MAP_COPY);
        probe_view("open.copy.view_read", copier, FILE_MAP_READ);
        CloseHandle(copier);
    }
    CloseHandle(reader);

    v = (DWORD)MapViewOfFile(a, FILE_MAP_WRITE, 0, 0, 0);
    *(volatile DWORD *)v = 0x13579BDFu;
    SetLastError(MARK);
    waited = WaitForSingleObject(a, 0);
    line("wait.ret", waited);
    line("wait.error", GetLastError());
    close("close.first", a);
    close("close.again", a);
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_READ, FALSE, "sake_filemap2_a");
    line("views_only.open.ok", opened != NULL ? 1u : 0u);
    line("views_only.open.error", GetLastError());
    if (opened != NULL) {
        DWORD w = (DWORD)MapViewOfFile(opened, FILE_MAP_READ, 0, 0, 0);
        line("views_only.value", w != 0 ? *(volatile DWORD *)w : 0u);
        if (w != 0) UnmapViewOfFile((LPCVOID)w);
        CloseHandle(opened);
    }
    SetLastError(MARK);
    a = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x1000, "sake_filemap2_a");
    line("views_only.create.ok", a != NULL ? 1u : 0u);
    line("views_only.create.error", GetLastError());
    if (a != NULL) CloseHandle(a);
    ret = UnmapViewOfFile((LPCVOID)v);
    line("views_only.unmap", (DWORD)ret);
    SetLastError(MARK);
    opened = OpenFileMappingA(FILE_MAP_READ, FALSE, "sake_filemap2_a");
    line("unmapped.open.ok", opened != NULL ? 1u : 0u);
    line("unmapped.open.error", GetLastError());
    if (opened != NULL) CloseHandle(opened);
}

static void flags(void) {
    probe_create("flags.high", PAGE_READWRITE, 1, 0);
    probe_create("flags.image", PAGE_READWRITE | SEC_IMAGE, 0, 0x1000);
    probe_create("flags.nocache", PAGE_READWRITE | SEC_NOCACHE, 0, 0x1000);
    probe_create("flags.guard", PAGE_READWRITE | PAGE_GUARD, 0, 0x1000);
    probe_create("flags.reserve_commit", PAGE_READWRITE | SEC_RESERVE | SEC_COMMIT, 0, 0x1000);
    probe_create("flags.reserve_readonly", PAGE_READONLY | SEC_RESERVE, 0, 0x1000);
}

static void commit(const char *name, DWORD base, DWORD offset, DWORD size, DWORD type, DWORD protect) {
    DWORD at;
    SetLastError(MARK);
    at = (DWORD)VirtualAlloc((LPVOID)(base + offset), size, type, protect);
    put(name);
    put(":\r\n");
    line("  ok", at != 0 ? 1u : 0u);
    line("  at", at != 0 ? at - base : 0u);
    line("  error", GetLastError());
}

static void reserved(void) {
    HANDLE s = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE | SEC_RESERVE, 0, 0x4000, NULL);
    DWORD v = (DWORD)MapViewOfFile(s, FILE_MAP_WRITE, 0, 0, 0);
    DWORD c = (DWORD)MapViewOfFile(s, FILE_MAP_COPY, 0, 0, 0);
    DWORD r = (DWORD)MapViewOfFile(s, FILE_MAP_READ, 0, 0, 0);
    DWORD old = 0xEEEEEEEEu;
    BOOL ret;
    commit("reserve.commit_readonly", v, 0, 0x1000, MEM_COMMIT, PAGE_READONLY);
    query("reserve.commit_readonly.query", v, v);
    query("reserve.commit_readonly.query_read", r, r);
    commit("reserve.reserve_only", v, 0x1000, 0x1000, MEM_RESERVE, PAGE_READWRITE);
    commit("reserve.commit_copy_view", c, 0x1000, 0x1000, MEM_COMMIT, PAGE_READWRITE);
    query("reserve.commit_copy_view.query", c, c + 0x1000);
    query("reserve.commit_copy_view.query_write", v, v + 0x1000);
    commit("reserve.commit_writecopy", c, 0x2000, 0x1000, MEM_COMMIT, PAGE_WRITECOPY);
    query("reserve.commit_writecopy.query", c, c + 0x2000);
    commit("reserve.commit_all", v, 0, 0x4000, MEM_COMMIT, PAGE_READWRITE);
    query("reserve.commit_all.query", v, v);
    query("reserve.commit_all.query_copy", c, c);
    commit("reserve.commit_past", v, 0x3000, 0x2000, MEM_COMMIT, PAGE_READWRITE);
    SetLastError(MARK);
    ret = VirtualFree((LPVOID)(v + 0x1000), 0x1000, MEM_DECOMMIT);
    line("reserve.decommit.ret", (DWORD)ret);
    line("reserve.decommit.error", GetLastError());
    *(volatile DWORD *)(c + 0x3000) = 0x24682468u;
    query("copy.written.query", c, c + 0x3000);
    SetLastError(MARK);
    ret = VirtualProtect((LPVOID)(c + 0x3000), 0x1000, PAGE_WRITECOPY, &old);
    line("copy.written.protect_writecopy.ret", (DWORD)ret);
    line("copy.written.protect_writecopy.error", GetLastError());
    line("copy.written.protect_writecopy.old", old);
    query("copy.written.protect_writecopy.query", c, c + 0x3000);
    old = 0xEEEEEEEEu;
    SetLastError(MARK);
    ret = VirtualProtect((LPVOID)c, 0x1000, PAGE_READWRITE, &old);
    line("copy.unwritten.protect_rw.ret", (DWORD)ret);
    line("copy.unwritten.protect_rw.error", GetLastError());
    line("copy.unwritten.protect_rw.old", old);
    query("copy.unwritten.protect_rw.query", c, c);
    unmap("reserve.unmap_middle", v + 0x2345);
    UnmapViewOfFile((LPCVOID)c);
    UnmapViewOfFile((LPCVOID)r);
    CloseHandle(s);
}

static void placed_inside(void) {
    HANDLE s = CreateFileMappingA(INVALID_HANDLE_VALUE, NULL, PAGE_READWRITE, 0, 0x1001, NULL);
    DWORD region = (DWORD)VirtualAlloc(NULL, 0x40000, MEM_RESERVE, PAGE_READWRITE);
    DWORD v;
    SetLastError(MARK);
    v = (DWORD)MapViewOfFileEx(s, FILE_MAP_WRITE, 0, 0, 0, (LPVOID)(region + 0x10000));
    put("inside_reserved:\r\n");
    line("  ok", v != 0 ? 1u : 0u);
    line("  error", GetLastError());
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    VirtualFree((LPVOID)region, 0, MEM_RELEASE);
    v = (DWORD)MapViewOfFile(s, FILE_MAP_WRITE, 0, 0, 0);
    query("odd.query", v, v);
    line("odd.past_size", *(volatile DWORD *)(v + 0x1FFC));
    *(volatile DWORD *)(v + 0x1FFC) = 0x55AA55AAu;
    line("odd.past_size_written", *(volatile DWORD *)(v + 0x1FFC));
    UnmapViewOfFile((LPCVOID)v);
    CloseHandle(s);
}

void __cdecl entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    accesses();
    handles();
    flags();
    reserved();
    placed_inside();
    ExitProcess(42);
}
