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
 *   空のファイル、読むだけで開いたファイルへの書ける写像、FILE_MAP_COPY がファイルを変えないこと
 *   (guest/filemapfile.c)。
 *
 * アドレスとハンドルの数値は書かず、見え方の先頭との差と、真偽だけを書く。
 */
#include "mapview.h"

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
    query("view.protect_writecopy.query", v1, v1);
    *(volatile DWORD *)(v1 + 0x18) = 0x42424242u;
    line("view.protect_writecopy.written", *(volatile DWORD *)(v1 + 0x18));
    line("view.protect_writecopy.shared", *(volatile DWORD *)(v2 + 0x18));
    query("view.protect_writecopy.query_written", v1, v1);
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

void __cdecl entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    creation();
    views();
    placed();
    ExitProcess(42);
}
