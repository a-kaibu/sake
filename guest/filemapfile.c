/*
 * ファイルの写像 (kernel32 の CreateFileMappingA・MapViewOfFile・FlushViewOfFile) の縦断シナリオ: 中身の見え方、
 * WriteFile・ReadFile との一貫性、見え方への書き込み、大きさを伸ばす写像、空のファイル、読むだけで開いたファイルへの
 * 書ける写像、FILE_MAP_COPY がファイルを変えないこと、見え方のあるファイルを縮めること。
 */
#include "mapview.h"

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
    files();
    ExitProcess(42);
}
