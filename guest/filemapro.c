/*
 * ファイルを裏に持つ、読むだけ (PAGE_READONLY) と書くまで共有 (PAGE_WRITECOPY) の写像の縦断シナリオ
 * (kernel32 の CreateFileMappingA・CreateFileMappingW・MapViewOfFile):
 *
 * - 中身と大きさ: 空のファイル、ファイルより小さい・大きい写像、ページの途中で終わる末尾、位置と長さ。
 * - WriteFile との一貫性: 見え方の中、末尾を越えて伸ばす書き込み、二つの写像、書いたページの私的な写し。
 * - ハンドルの権利: 書くだけで開いた・閉じた・ファイルでないハンドル。
 * - 写像か見え方が残る間の、SetEndOfFile・CREATE_ALWAYS・TRUNCATE_EXISTING・DeleteFileA・MoveFileA・CopyFileA。
 * - 実行の権限を持つ保護の指定。名前の付いた写像。
 *
 * 場合ごとに新しいファイルを作るので、前の場合の成否は次に効かない。
 */
#include "mapview.h"

IMPORT HANDLE WINAPI CreateFileMappingW(HANDLE file, LPVOID security, DWORD protect, DWORD high, DWORD low, const unsigned short *name);
IMPORT HANDLE WINAPI CreateEventA(LPVOID security, BOOL manual, BOOL initial, LPCSTR name);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);
IMPORT BOOL WINAPI MoveFileA(LPCSTR from, LPCSTR to);
IMPORT BOOL WINAPI MoveFileExA(LPCSTR from, LPCSTR to, DWORD flags);
IMPORT BOOL WINAPI CopyFileA(LPCSTR from, LPCSTR to, BOOL fail_if_exists);

#define SHARE_ALL 7u

static char file_name[] = "mapa.tmp";
static char moved_name[] = "mapmoved.tmp";
static char other_name[] = "mapother.tmp";
static unsigned char block[0x400];

/* `size` バイトのファイルを作り、読み書きで開いたハンドルを返す。4 バイトごとの語は位置そのもの。 */
static HANDLE fresh(DWORD size) {
    HANDLE file;
    DWORD done = 0;
    DWORD at = 0;
    DeleteFileA(file_name);
    file = CreateFileA(file_name, GENERIC_READ | GENERIC_WRITE, SHARE_ALL, NULL, CREATE_ALWAYS, 0x80u, NULL);
    while (at < size) {
        DWORD part = size - at < sizeof block ? size - at : sizeof block;
        for (DWORD i = 0; i + 4 <= sizeof block; i += 4) {
            *(DWORD *)(block + i) = (at + i) | 0x40000000u;
        }
        WriteFile(file, block, part, &done, NULL);
        at += part;
    }
    return file;
}

static HANDLE reopen(DWORD access, DWORD disposition) {
    return CreateFileA(file_name, access, SHARE_ALL, NULL, disposition, 0x80u, NULL);
}

static DWORD word_at(DWORD address) {
    return *(volatile DWORD *)address;
}

static void write_at(HANDLE file, DWORD offset, DWORD value) {
    DWORD done = 0;
    SetFilePointer(file, (LONG)offset, NULL, FILE_BEGIN);
    WriteFile(file, &value, 4, &done, NULL);
}

static void verdict(const char *name, BOOL ret) {
    DWORD error = GetLastError();
    put(name);
    put(":\r\n");
    line("  ret", ret != 0 ? 1u : 0u);
    line("  error", error);
}

/* 中身と大きさ。 */
static void sizes(void) {
    HANDLE file = fresh(0);
    HANDLE mapping;
    DWORD v;
    mapping = create("empty.whole", file, PAGE_READONLY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("empty.sized", file, PAGE_READONLY, 0, 0x1000, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("empty.copy", file, PAGE_WRITECOPY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    CloseHandle(file);

    file = fresh(0x12345);
    mapping = create("whole", file, PAGE_READONLY, 0, 0, NULL);
    v = view("whole.view", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        query("whole.query", v, v);
        line("whole.first", word_at(v));
        line("whole.middle", word_at(v + 0x10000));
        line("whole.last", word_at(v + 0x12340));
        line("whole.tail", word_at(v + 0x12344));
        line("whole.page_end", word_at(v + 0x12FFC));
        try_write("whole.write", v, 0);
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("whole.offset", mapping, FILE_MAP_READ, 0, GRANULE, 0);
    if (v != 0) {
        query("whole.offset.query", v, v);
        line("whole.offset.first", word_at(v));
        UnmapViewOfFile((LPCVOID)v);
    }
    v = view("whole.part", mapping, FILE_MAP_READ, 0, GRANULE, 0x2345);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.past_end_in_page", mapping, FILE_MAP_READ, 0, GRANULE, 0x2346);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.page_rounded", mapping, FILE_MAP_READ, 0, GRANULE, 0x3000);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.too_long", mapping, FILE_MAP_READ, 0, 0, 0x13001);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.offset_past", mapping, FILE_MAP_READ, 0, 0x20000, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.write_view", mapping, FILE_MAP_WRITE, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.all", mapping, FILE_MAP_ALL_ACCESS, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.execute", mapping, FILE_MAP_READ | FILE_MAP_EXECUTE, 0, 0, 0);
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    v = view("whole.copy", mapping, FILE_MAP_COPY, 0, 0, 0);
    if (v != 0) {
        query("whole.copy.query", v, v);
        *(volatile DWORD *)v = 0x51515151u;
        line("whole.copy.written", word_at(v));
        UnmapViewOfFile((LPCVOID)v);
    }
    CloseHandle(mapping);

    mapping = create("smaller", file, PAGE_READONLY, 0, 0x1801, NULL);
    v = view("smaller.view", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        query("smaller.query", v, v);
        line("smaller.inside", word_at(v + 0x1800));
        line("smaller.after", word_at(v + 0x1FFC));
        UnmapViewOfFile((LPCVOID)v);
    }
    CloseHandle(mapping);
    mapping = create("equal", file, PAGE_READONLY, 0, 0x12345, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("larger", file, PAGE_READONLY, 0, 0x12346, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("larger.copy", file, PAGE_WRITECOPY, 0, 0x12346, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("larger.high", file, PAGE_READONLY, 1, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("reserve", file, PAGE_READONLY | SEC_RESERVE, 0, 0, NULL);
    v = view("reserve.view", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        query("reserve.query", v, v);
        line("reserve.last", word_at(v + 0x12340));
        UnmapViewOfFile((LPCVOID)v);
    }
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("commit", file, PAGE_READONLY | SEC_COMMIT, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("noaccess", file, PAGE_NOACCESS, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("execute_read", file, PAGE_EXECUTE_READ, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    CloseHandle(file);

    SetLastError(MARK);
    file = fresh(0x1000);
    mapping = CreateFileMappingW(file, NULL, PAGE_READONLY, 0, 0, NULL);
    verdict("wide.create", mapping != NULL);
    v = view("wide.view", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        line("wide.last", word_at(v + 0xFFC));
        query("wide.query_next", v, v + 0x1000);
        UnmapViewOfFile((LPCVOID)v);
    }
    CloseHandle(mapping);
    CloseHandle(file);
}

/* WriteFile との一貫性。 */
static void coherence(void) {
    HANDLE file = fresh(0x1804);
    HANDLE first = create("same.first", file, PAGE_READONLY, 0, 0, NULL);
    HANDLE second = create("same.second", file, PAGE_WRITECOPY, 0, 0, NULL);
    DWORD v = view("same.first.view", first, FILE_MAP_READ, 0, 0, 0);
    DWORD c = view("same.second.view", second, FILE_MAP_COPY, 0, 0, 0);
    DWORD high = 0;
    if (v != 0 && c != 0) {
        *(volatile DWORD *)(c + 0x10) = 0x51515151u;
        write_at(file, 0x20, 0x61616161u);
        line("same.view_sees", word_at(v + 0x20));
        line("same.private_page_sees", word_at(c + 0x20));
        write_at(file, 0x1008, 0x62626262u);
        line("same.view_sees2", word_at(v + 0x1008));
        line("same.shared_page_sees", word_at(c + 0x1008));
        line("same.first_unchanged", word_at(v + 0x10));
        /* 末尾を越える書き込み (写像の最後のページの中と、その先)。 */
        write_at(file, 0x1810, 0x63636363u);
        line("same.size", GetFileSize(file, &high));
        line("same.view_sees_past_end", word_at(v + 0x1810));
        line("same.gap", word_at(v + 0x1808));
        write_at(file, 0x3000, 0x64646464u);
        line("same.size2", GetFileSize(file, &high));
        query("same.query", v, v);
    }
    unmap("same.unmap", v);
    v = view("same.again", first, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) {
        line("same.again.past_end", word_at(v + 0x1810));
        UnmapViewOfFile((LPCVOID)v);
    }
    unmap("same.unmap2", c);
    c = view("same.copy_again", second, FILE_MAP_COPY, 0, 0, 0);
    if (c != 0) {
        line("same.copy_again.forgets", word_at(c + 0x10));
        UnmapViewOfFile((LPCVOID)c);
    }
    CloseHandle(first);
    CloseHandle(second);
    CloseHandle(file);
}

/* ハンドルの権利。 */
static void handles(void) {
    HANDLE file = fresh(0x100);
    HANDLE writer;
    HANDLE event;
    HANDLE mapping;
    CloseHandle(file);
    writer = reopen(GENERIC_WRITE, OPEN_EXISTING);
    mapping = create("writer.readonly", writer, PAGE_READONLY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("writer.writecopy", writer, PAGE_WRITECOPY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    CloseHandle(writer);
    file = reopen(GENERIC_READ, OPEN_EXISTING);
    mapping = create("reader.readonly", file, PAGE_READONLY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("reader.writecopy", file, PAGE_WRITECOPY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("reader.readwrite", file, PAGE_READWRITE, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    mapping = create("reader.execute", file, PAGE_EXECUTE_READ, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    CloseHandle(file);
    mapping = create("closed.readonly", file, PAGE_READONLY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    event = CreateEventA(NULL, 1, 0, NULL);
    mapping = create("event.readonly", event, PAGE_READONLY, 0, 0, NULL);
    if (mapping != NULL) CloseHandle(mapping);
    CloseHandle(event);
}

/* 写像 (hold_view なら見え方だけ) が残る間に変える。 */
static void changes(const char *what, BOOL hold_view, DWORD protect) {
    static const char *const cases[] = {"shrink", "same_size", "extend", "zero", "always", "truncate", "delete", "move", "replace", "copy_over", "copy_from"};
    put(what);
    put("\r\n");
    for (DWORD i = 0; i < sizeof cases / sizeof cases[0]; i++) {
        HANDLE file = fresh(0x1800);
        HANDLE mapping = CreateFileMappingA(file, NULL, protect, 0, 0, NULL);
        DWORD v = (DWORD)MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        HANDLE other = INVALID_HANDLE_VALUE;
        HANDLE made;
        BOOL ret = 0;
        DWORD high = 0;
        if (hold_view) {
            CloseHandle(mapping);
        } else {
            UnmapViewOfFile((LPCVOID)v);
        }
        made = CreateFileA(other_name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
        CloseHandle(made);
        if (i >= 4) {
            CloseHandle(file);
        }
        SetLastError(MARK);
        switch (i) {
        case 0:
        case 1:
        case 2:
        case 3:
            SetFilePointer(file, i == 0 ? 0x1000 : i == 1 ? 0x1800 : i == 2 ? 0x2800 : 0, NULL, FILE_BEGIN);
            SetLastError(MARK);
            ret = SetEndOfFile(file);
            break;
        case 4:
            other = reopen(GENERIC_READ | GENERIC_WRITE, CREATE_ALWAYS);
            ret = other != INVALID_HANDLE_VALUE;
            break;
        case 5:
            other = reopen(GENERIC_READ | GENERIC_WRITE, 5u);
            ret = other != INVALID_HANDLE_VALUE;
            break;
        case 6:
            ret = DeleteFileA(file_name);
            break;
        case 7:
            ret = MoveFileA(file_name, moved_name);
            break;
        case 8:
            ret = MoveFileExA(other_name, file_name, 1);
            break;
        case 9:
            ret = CopyFileA(other_name, file_name, 0);
            break;
        default:
            ret = CopyFileA(file_name, moved_name, 0);
            break;
        }
        verdict(cases[i], ret);
        if (i < 4) {
            line("  size", GetFileSize(file, &high));
            CloseHandle(file);
        } else {
            SetLastError(MARK);
            line("  attributes", GetFileAttributesA(file_name));
            line("  attributes_error", GetLastError());
        }
        if (other != INVALID_HANDLE_VALUE) {
            CloseHandle(other);
        }
        if (hold_view) {
            line("  still", word_at(v + 0x1000));
            UnmapViewOfFile((LPCVOID)v);
        } else {
            CloseHandle(mapping);
        }
        SetLastError(MARK);
        line("  attributes_after", GetFileAttributesA(file_name));
        DeleteFileA(file_name);
        DeleteFileA(moved_name);
        DeleteFileA(other_name);
    }
}

/* 名前の付いた写像と、ファイルのハンドルを閉じた後。 */
static void names(void) {
    HANDLE file = fresh(0x1000);
    HANDLE mapping = create("named.create", file, PAGE_READONLY, 0, 0, "sake-filemapro");
    HANDLE again = create("named.again", file, PAGE_READONLY, 0, 0, "sake-filemapro");
    HANDLE pagefile = create("named.pagefile", INVALID_HANDLE_VALUE, PAGE_READWRITE, 0, 0x1000, "sake-filemapro");
    HANDLE exclusive;
    DWORD v;
    if (again != NULL) CloseHandle(again);
    if (pagefile != NULL) CloseHandle(pagefile);
    CloseHandle(file);
    v = view("named.after_close", mapping, FILE_MAP_READ, 0, 0, 0);
    if (v != 0) line("named.after_close.last", word_at(v + 0xFFC));
    /* 写像が残る間に、共有を許さずに開く。 */
    SetLastError(MARK);
    exclusive = CreateFileA(file_name, GENERIC_READ | GENERIC_WRITE, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    verdict("named.exclusive", exclusive != INVALID_HANDLE_VALUE);
    if (exclusive != INVALID_HANDLE_VALUE) {
        write_at(exclusive, 0xFFC, 0x65656565u);
        if (v != 0) line("named.exclusive.seen", word_at(v + 0xFFC));
        CloseHandle(exclusive);
    }
    if (v != 0) UnmapViewOfFile((LPCVOID)v);
    CloseHandle(mapping);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    sizes();
    coherence();
    handles();
    changes("held_mapping", 0, PAGE_READONLY);
    changes("held_view", 1, PAGE_READONLY);
    changes("held_copy_view", 1, PAGE_WRITECOPY);
    names();
    DeleteFileA(file_name);
    ExitProcess(42);
}
