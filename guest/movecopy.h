/*
 * ファイルの移動と写し (kernel32 の MoveFileA・MoveFileExA・CopyFileA と、その W 版) の縦断シナリオ。movecopy.c は A 版を、
 * movecopyw.c (MC_WIDE) は同じ列を W 版で動かす。
 *
 * 作業ディレクトリに a.tmp ("AAAA") と b.tmp ("BBBBBB") を作り、移す先が無い・在る・同じ名前・大文字と小文字だけ違う・
 * 無いディレクトリの中・ディレクトリそのもの・開いている元、置き換える旗・未知の旗、写す先が無い・在る (上書きの有無)・
 * 元が無い・元がディレクトリ・自分自身・開いている先・開いている元のそれぞれの戻り値と最後のエラー、後に残った名前と
 * 中身を書く。続けて、ディレクトリを在る名前・自分の下・開いているファイルごと移す、FILE_SHARE_DELETE で開いている
 * 先を置き換える、旗の組、FILE_ATTRIBUTE_TEMPORARY のファイルを写す・移す、大文字と小文字だけ違う自分自身へ写す、
 * 書くために開いている先へ写すの答えを書く。各呼び出しの前に最後のエラーを 1234 にする。終わりに作ったものを消す。
 */
#include "out.h"

#ifdef MC_WIDE
typedef const unsigned short *NAME;
#define MC(name) name##W

static unsigned short wide[2][64];

/* 名前 (この列の名前は全て ASCII) を UTF-16 にする。which は同時に渡す二つの名前の入れ物。 */
static NAME spelled(const char *text, int which) {
    DWORD i = 0;
    while (text[i] != 0) {
        wide[which][i] = (unsigned char)text[i];
        i++;
    }
    wide[which][i] = 0;
    return wide[which];
}
#else
typedef LPCSTR NAME;
#define MC(name) name##A
#define spelled(text, which) (text)
#endif

IMPORT BOOL WINAPI MC(MoveFile)(NAME from, NAME to);
IMPORT BOOL WINAPI MC(MoveFileEx)(NAME from, NAME to, DWORD flags);
IMPORT BOOL WINAPI MC(CopyFile)(NAME from, NAME to, BOOL fail_if_exists);
IMPORT DWORD WINAPI GetFileAttributesA(LPCSTR name);

#define MARK 1234u
#define MOVEFILE_REPLACE_EXISTING 1u
#define MOVEFILE_COPY_ALLOWED 2u

static void put_value(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
}

static void make(const char *name, const char *text, DWORD len) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x80u, NULL);
    WriteFile(file, text, len, &done, NULL);
    CloseHandle(file);
}

/* 名前の属性 (無ければ 0xffffffff と最後のエラー) と、ファイルなら最初の 8 バイトまでの中身。 */
static void show(const char *label, const char *name) {
    DWORD attributes;
    DWORD error;
    DWORD done = 0;
    DWORD i;
    unsigned char bytes[8];
    HANDLE file;
    SetLastError(MARK);
    attributes = GetFileAttributesA(name);
    error = GetLastError();
    put(label);
    put(" ");
    put(name);
    put_value(" attributes", attributes);
    put_value(" error", error);
    if (attributes != 0xFFFFFFFFu && (attributes & 0x10u) == 0) {
        file = CreateFileA(name, GENERIC_READ, 1u | 2u, NULL, OPEN_EXISTING, 0x80u, NULL);
        ReadFile(file, bytes, sizeof bytes, &done, NULL);
        CloseHandle(file);
        put(" bytes=");
        for (i = 0; i < done; i++) {
            put_hex(bytes[i]);
            put(i + 1 < done ? "," : "");
        }
    }
    put("\r\n");
}

static void answer(const char *label, BOOL done) {
    DWORD error = GetLastError();
    put(label);
    put_value(" result", (DWORD)done);
    put_value(" error", error);
    put("\r\n");
}

static void move(const char *label, const char *from, const char *to) {
    SetLastError(MARK);
    answer(label, MC(MoveFile)(spelled(from, 0), spelled(to, 1)));
}

static void move_ex(const char *label, const char *from, const char *to, DWORD flags) {
    SetLastError(MARK);
    answer(label, MC(MoveFileEx)(spelled(from, 0), spelled(to, 1), flags));
}

static void copy(const char *label, const char *from, const char *to, BOOL fail) {
    SetLastError(MARK);
    answer(label, MC(CopyFile)(spelled(from, 0), spelled(to, 1), fail));
}

static void moves(void) {
    HANDLE held;
    make("a.tmp", "AAAA", 4);
    make("b.tmp", "BBBBBB", 6);
    move("move.absent", "a.tmp", "c.tmp");
    show("move.absent.from", "a.tmp");
    show("move.absent.to", "c.tmp");
    move("move.exists", "c.tmp", "b.tmp");
    show("move.exists.from", "c.tmp");
    show("move.exists.to", "b.tmp");
    move("move.missing", "nothing.tmp", "x.tmp");
    move("move.same", "c.tmp", "c.tmp");
    show("move.same.name", "c.tmp");
    move("move.case", "c.tmp", "C.TMP");
    show("move.case.name", "c.tmp");
    move("move.no_dir", "c.tmp", "nodir\\c.tmp");
    CreateDirectoryA("d.dir", NULL);
    make("d.dir\\in.tmp", "IN", 2);
    move("move.dir", "d.dir", "e.dir");
    show("move.dir.from", "d.dir");
    show("move.dir.to", "e.dir");
    show("move.dir.inside", "e.dir\\in.tmp");
    move("move.into_dir_name", "c.tmp", "e.dir");
    move("move.into_dir", "c.tmp", "e.dir\\c.tmp");
    show("move.into_dir.to", "e.dir\\c.tmp");
    move("move.back", "e.dir\\c.tmp", "c.tmp");
    held = CreateFileA("c.tmp", GENERIC_READ, 1u | 2u, NULL, OPEN_EXISTING, 0x80u, NULL);
    move("move.open_source", "c.tmp", "g.tmp");
    show("move.open_source.from", "c.tmp");
    CloseHandle(held);
    held = CreateFileA("c.tmp", GENERIC_READ, 1u | 2u | 4u, NULL, OPEN_EXISTING, 0x80u, NULL);
    move("move.open_shared_delete", "c.tmp", "g.tmp");
    show("move.open_shared_delete.to", "g.tmp");
    CloseHandle(held);
    move("move.shared_back", "g.tmp", "c.tmp");

    move_ex("ex.zero_exists", "c.tmp", "b.tmp", 0);
    move_ex("ex.unknown_flag", "c.tmp", "h.tmp", 0x100u);
    show("ex.unknown_flag.to", "h.tmp");
    move_ex("ex.copy_allowed", "c.tmp", "h.tmp", MOVEFILE_COPY_ALLOWED);
    show("ex.copy_allowed.to", "h.tmp");
    move_ex("ex.replace_onto_dir", "h.tmp", "e.dir", MOVEFILE_REPLACE_EXISTING);
    move_ex("ex.replace", "h.tmp", "b.tmp", MOVEFILE_REPLACE_EXISTING);
    show("ex.replace.from", "h.tmp");
    show("ex.replace.to", "b.tmp");
    make("a.tmp", "AAAA", 4);
    held = CreateFileA("b.tmp", GENERIC_READ, 1u | 2u, NULL, OPEN_EXISTING, 0x80u, NULL);
    move_ex("ex.replace_open_target", "a.tmp", "b.tmp", MOVEFILE_REPLACE_EXISTING);
    show("ex.replace_open_target.to", "b.tmp");
    CloseHandle(held);
    move_ex("ex.replace_missing_target", "a.tmp", "i.tmp", MOVEFILE_REPLACE_EXISTING);
    show("ex.replace_missing_target.to", "i.tmp");
}

static void copies(void) {
    HANDLE held;
    copy("copy.absent", "b.tmp", "f.tmp", TRUE);
    show("copy.absent.from", "b.tmp");
    show("copy.absent.to", "f.tmp");
    make("f.tmp", "FFFFFFFFF", 9);
    copy("copy.exists_fail", "i.tmp", "f.tmp", TRUE);
    show("copy.exists_fail.to", "f.tmp");
    copy("copy.exists_overwrite", "i.tmp", "f.tmp", FALSE);
    show("copy.exists_overwrite.to", "f.tmp");
    copy("copy.missing", "nothing.tmp", "j.tmp", FALSE);
    show("copy.missing.to", "j.tmp");
    copy("copy.dir", "e.dir", "k.tmp", FALSE);
    show("copy.dir.to", "k.tmp");
    copy("copy.onto_dir", "f.tmp", "e.dir", FALSE);
    copy("copy.self", "f.tmp", "f.tmp", FALSE);
    show("copy.self.name", "f.tmp");
    copy("copy.self_fail", "f.tmp", "f.tmp", TRUE);
    copy("copy.no_dir", "f.tmp", "nodir\\f.tmp", FALSE);
    held = CreateFileA("f.tmp", GENERIC_READ, 1u | 2u, NULL, OPEN_EXISTING, 0x80u, NULL);
    copy("copy.open_target_shared", "b.tmp", "f.tmp", FALSE);
    show("copy.open_target_shared.to", "f.tmp");
    CloseHandle(held);
    held = CreateFileA("f.tmp", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    copy("copy.open_target_exclusive", "i.tmp", "f.tmp", FALSE);
    CloseHandle(held);
    show("copy.open_target_exclusive.to", "f.tmp");
    held = CreateFileA("i.tmp", GENERIC_READ | GENERIC_WRITE, 1u, NULL, OPEN_EXISTING, 0x80u, NULL);
    copy("copy.open_source_read_share", "i.tmp", "l.tmp", FALSE);
    show("copy.open_source_read_share.to", "l.tmp");
    CloseHandle(held);
    held = CreateFileA("i.tmp", GENERIC_READ, 0, NULL, OPEN_EXISTING, 0x80u, NULL);
    copy("copy.open_source_exclusive", "i.tmp", "m.tmp", FALSE);
    show("copy.open_source_exclusive.to", "m.tmp");
    CloseHandle(held);
    make("empty.tmp", "", 0);
    copy("copy.empty", "empty.tmp", "n.tmp", FALSE);
    show("copy.empty.to", "n.tmp");
}

static void make_temporary(const char *name) {
    DWORD done = 0;
    HANDLE file = CreateFileA(name, GENERIC_READ | GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0x100u, NULL);
    WriteFile(file, "TT", 2, &done, NULL);
    CloseHandle(file);
}

static void extras(void) {
    HANDLE held;
    copy("copy.onto_dir_fail", "f.tmp", "e.dir", TRUE);
    copy("copy.self_case", "f.tmp", "F.TMP", FALSE);
    copy("copy.self_case_fail", "f.tmp", "F.TMP", TRUE);
    held = CreateFileA("f.tmp", GENERIC_WRITE, 1u | 2u, NULL, OPEN_EXISTING, 0x80u, NULL);
    copy("copy.open_target_writer", "empty.tmp", "f.tmp", FALSE);
    CloseHandle(held);
    show("copy.open_target_writer.to", "f.tmp");
    held = CreateFileA("i.tmp", GENERIC_READ, 1u, NULL, OPEN_EXISTING, 0x80u, NULL);
    copy("copy.open_source_reader", "i.tmp", "o.tmp", FALSE);
    CloseHandle(held);
    show("copy.open_source_reader.to", "o.tmp");

    move("move.dir_onto_file", "e.dir", "f.tmp");
    CreateDirectoryA("o.dir", NULL);
    move("move.dir_onto_dir", "e.dir", "o.dir");
    move_ex("ex.dir_onto_dir_replace", "e.dir", "o.dir", MOVEFILE_REPLACE_EXISTING);
    show("ex.dir_onto_dir_replace.from", "e.dir");
    show("ex.dir_onto_dir_replace.to", "o.dir");
    RemoveDirectoryA("o.dir");
    move("move.dir_into_itself", "e.dir", "e.dir\\sub");
    show("move.dir_into_itself.from", "e.dir");
    move_ex("ex.dir_replace_missing", "e.dir", "p.dir", MOVEFILE_REPLACE_EXISTING);
    show("ex.dir_replace_missing.to", "p.dir\\in.tmp");
    move("move.dir_back", "p.dir", "e.dir");
    held = CreateFileA("e.dir\\in.tmp", GENERIC_READ, 1u | 2u, NULL, OPEN_EXISTING, 0x80u, NULL);
    move("move.dir_open_inside", "e.dir", "q.dir");
    show("move.dir_open_inside.from", "e.dir");
    CloseHandle(held);
    held = CreateFileA("e.dir\\in.tmp", GENERIC_READ, 1u | 2u | 4u, NULL, OPEN_EXISTING, 0x80u, NULL);
    move("move.dir_open_inside_shared_delete", "e.dir", "q.dir");
    show("move.dir_open_inside_shared_delete.to", "q.dir\\in.tmp");
    CloseHandle(held);
    move("move.dir_open_back", "q.dir", "e.dir");
    CreateDirectoryA("z.dir", NULL);
    make("z.dir\\in.tmp", "ZZ", 2);
    make("y.tmp", "YYY", 3);
    move_ex("ex.dir_onto_file_replace", "z.dir", "y.tmp", MOVEFILE_REPLACE_EXISTING);
    show("ex.dir_onto_file_replace.from", "z.dir");
    show("ex.dir_onto_file_replace.to", "y.tmp");
    show("ex.dir_onto_file_replace.inside", "y.tmp\\in.tmp");

    make("r.tmp", "RRR", 3);
    held = CreateFileA("b.tmp", GENERIC_READ, 1u | 2u | 4u, NULL, OPEN_EXISTING, 0x80u, NULL);
    move_ex("ex.replace_open_target_shared_delete", "r.tmp", "b.tmp", MOVEFILE_REPLACE_EXISTING);
    show("ex.replace_open_target_shared_delete.from", "r.tmp");
    show("ex.replace_open_target_shared_delete.to", "b.tmp");
    CloseHandle(held);
    make("r.tmp", "RRR", 3);
    move_ex("ex.flags_three", "r.tmp", "b.tmp", MOVEFILE_REPLACE_EXISTING | MOVEFILE_COPY_ALLOWED);
    show("ex.flags_three.to", "b.tmp");
    move_ex("ex.copy_allowed_ok", "b.tmp", "s.tmp", MOVEFILE_COPY_ALLOWED);
    show("ex.copy_allowed_ok.to", "s.tmp");
    move_ex("ex.write_through", "s.tmp", "b.tmp", 8u);
    show("ex.write_through.to", "b.tmp");

    make_temporary("t.tmp");
    copy("copy.temporary_source", "t.tmp", "u.tmp", FALSE);
    show("copy.temporary_source.to", "u.tmp");
    copy("copy.onto_temporary", "i.tmp", "t.tmp", FALSE);
    show("copy.onto_temporary.to", "t.tmp");
    make_temporary("v.tmp");
    move("move.temporary", "v.tmp", "w.tmp");
    show("move.temporary.to", "w.tmp");
    move_ex("ex.replace_temporary", "u.tmp", "w.tmp", MOVEFILE_REPLACE_EXISTING);
    show("ex.replace_temporary.to", "w.tmp");
}

static void tidy(const char *name) {
    SetLastError(MARK);
    DeleteFileA(name);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("movecopy: start\r\n");
    moves();
    copies();
    extras();
    tidy("a.tmp");
    tidy("b.tmp");
    tidy("c.tmp");
    tidy("f.tmp");
    tidy("g.tmp");
    tidy("h.tmp");
    tidy("i.tmp");
    tidy("j.tmp");
    tidy("k.tmp");
    tidy("l.tmp");
    tidy("m.tmp");
    tidy("n.tmp");
    tidy("x.tmp");
    tidy("empty.tmp");
    tidy("o.tmp");
    tidy("r.tmp");
    tidy("s.tmp");
    tidy("t.tmp");
    tidy("u.tmp");
    tidy("v.tmp");
    tidy("w.tmp");
    tidy("p.dir\\in.tmp");
    tidy("y.tmp\\in.tmp");
    tidy("z.dir\\in.tmp");
    tidy("y.tmp");
    tidy("q.dir\\in.tmp");
    tidy("e.dir\\in.tmp");
    tidy("e.dir\\c.tmp");
    tidy("e.dir\\k.tmp");
    RemoveDirectoryA("e.dir");
    RemoveDirectoryA("d.dir");
    RemoveDirectoryA("o.dir");
    RemoveDirectoryA("p.dir");
    RemoveDirectoryA("q.dir");
    RemoveDirectoryA("y.tmp");
    RemoveDirectoryA("z.dir");
    ExitProcess(42);
}
