/*
 * アトムと窓のプロパティの縦断シナリオ (kernel32 の GlobalAddAtomA・GlobalFindAtomA・GlobalGetAtomNameA・
 * GlobalDeleteAtom と、user32 の RegisterWindowMessageA・SetPropA・GetPropA・RemovePropA)。
 * 吉里吉里2 (VCL の Controls の初期化) は "Delphi%.8X" と "ControlOfs%.8X%.8X" を GlobalAddAtomA で登録し、
 * そのアトムで窓にプロパティを付ける。
 *
 * - 名前のアトム: 0xC000 以上か、二度目と大文字小文字の違う名前も同じアトムか、GlobalFindAtomA、GlobalGetAtomNameA
 *   (大きさ 0・1・5・ちょうど・大きい)、参照の数の分の GlobalDeleteAtom と、その後。
 * - 整数のアトム: "#123"・"#0"・"#49151"・"#49152"・"#65535"・"#65536"・"#12a"・"#"、MAKEINTATOM(7)・(0)・(0xC000)、
 *   その名前と削除。
 * - 空の名前、255 文字と 256 文字の名前、NULL。
 * - RegisterWindowMessageA (0xC000 以上か、二度目も同じか、同じ名前のグローバルのアトムと同じか)。
 * - 窓のプロパティ: 名前とアトムでの SetPropA・GetPropA・RemovePropA、無い名前、二度目の RemovePropA、NULL の窓。
 *   DestroyWindow と、窓を壊さずに終わったスレッド (窓はスレッドとともに壊れる) が戻すアトムの参照の数。
 *
 * アトムの数値は実行ごとに違いうるので書かず、範囲と、どのアトムと同じかだけを書く (整数のアトムは数値を書く)。
 * 各行の前に最後のエラーを 1234 にする。
 */
#include "out.h"
#include "user.h"

IMPORT ATOM WINAPI GlobalAddAtomA(LPCSTR name);
IMPORT ATOM WINAPI GlobalFindAtomA(LPCSTR name);
IMPORT UINT WINAPI GlobalGetAtomNameA(ATOM atom, char *buffer, int size);
IMPORT ATOM WINAPI GlobalDeleteAtom(ATOM atom);
IMPORT UINT WINAPI RegisterWindowMessageA(LPCSTR name);
IMPORT BOOL WINAPI SetPropA(HWND hwnd, LPCSTR name, HANDLE data);
IMPORT HANDLE WINAPI GetPropA(HWND hwnd, LPCSTR name);
IMPORT HANDLE WINAPI RemovePropA(HWND hwnd, LPCSTR name);

#define MARK 1234u
#define NAME_ATOM(atom) ((LPCSTR)(DWORD)(atom))

static char text[300];
static char got[300];
static ATOM first;

/* アトムの値: 0、0xC000 以上なら first と同じか、整数のアトムなら数値。 */
static void atom(const char *name, ATOM value) {
    put(name);
    put("=");
    if (value >= 0xC000) {
        put(value == first ? "first" : "string");
    } else {
        put_hex(value);
    }
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void result(const char *name, DWORD value) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void atom_name(const char *name, ATOM value, int size) {
    UINT length;
    int i;
    for (i = 0; i < 300; i++) {
        got[i] = (char)0xEE;
    }
    SetLastError(MARK);
    length = GlobalGetAtomNameA(value, got, size);
    result(name, length);
    put(name);
    put(":");
    for (i = 0; i < 12 && i < size + 1; i++) {
        put(" ");
        put_hex((DWORD)(unsigned char)got[i]);
    }
    put("\r\n");
}

static ATOM added(const char *name, LPCSTR text_name) {
    ATOM value;
    SetLastError(MARK);
    value = GlobalAddAtomA(text_name);
    atom(name, value);
    return value;
}

static void integer(const char *name, LPCSTR text_name) {
    ATOM value = added(name, text_name);
    if (value != 0 && value < 0xC000) {
        atom_name(name, value, 16);
        SetLastError(MARK);
        result("  delete", GlobalDeleteAtom(value));
    }
}

/* Atom IDs may be recycled; check the name bytes, not a stale ID. */
static ATOM hash_prefixed_name(LPCSTR requested, UINT size,
                               const char *kind, const char *add_error, const char *name_matches) {
    char name[8];
    DWORD error;
    ATOM value;
    BOOL is_string;
    BOOL matches = FALSE;
    unsigned i;
    SetLastError(MARK);
    value = GlobalAddAtomA(requested);
    error = GetLastError();
    is_string = value >= 0xC000;
    line(kind, (DWORD)is_string);
    line(add_error, error);
    if (is_string && size < sizeof(name)) {
        for (i = 0; i < sizeof(name); i++) {
            name[i] = (char)0xEE;
        }
        matches = GlobalGetAtomNameA(value, name, sizeof(name)) == size && name[size] == 0;
        for (i = 0; i < size; i++) {
            matches = matches && name[i] == requested[i];
        }
    }
    line(name_matches, (DWORD)matches);
    return is_string ? value : 0;
}

/* 消したアトムの番号をどの順で使い直すか: 三つ足して一つ目と二つ目を消し、二つ足す (番号の差は実行ごとに違うので書かない)。 */
static void reuse(void) {
    ATOM a1 = GlobalAddAtomA("SakeReuse1");
    ATOM a2 = GlobalAddAtomA("SakeReuse2");
    ATOM a3 = GlobalAddAtomA("SakeReuse3");
    ATOM n1;
    ATOM n2;
    GlobalDeleteAtom(a1);
    GlobalDeleteAtom(a2);
    n1 = GlobalAddAtomA("SakeReuseN1");
    n2 = GlobalAddAtomA("SakeReuseN2");
    line("reuse.n1.is_a1", n1 == a1);
    line("reuse.n1.is_a2", n1 == a2);
    line("reuse.n2.is_a1", n2 == a1);
    line("reuse.n2.is_a2", n2 == a2);
    GlobalDeleteAtom(a3);
    GlobalDeleteAtom(n1);
    GlobalDeleteAtom(n2);
}

/* name の名前のアトムの参照の数 (見つからなくなるまで消した回数。最大 8)。 */
static void references(const char *name, LPCSTR text_name) {
    DWORD count = 0;
    ATOM value;
    while (count < 8 && (value = GlobalFindAtomA(text_name)) != 0) {
        GlobalDeleteAtom(value);
        count++;
    }
    line(name, count);
}

/* 窓を作って名前のプロパティを付け、壊さずに終わるスレッド。 */
static DWORD WINAPI prop_owner(LPVOID parameter) {
    HWND owned = CreateWindowExA(0, "SakeAtoms", "owner", 0x00CA0000u, 0, 0, 64, 64, NULL, NULL, (HINSTANCE)parameter, NULL);
    if (owned == NULL) {
        return 1;
    }
    return SetPropA(owned, "SakeThreadProp", (HANDLE)3) ? 0u : 2u;
}

static LRESULT CALLBACK proc(HWND hwnd, UINT msg, WPARAM wparam, LPARAM lparam) {
    return DefWindowProcA(hwnd, msg, wparam, lparam);
}

void entry(void) {
    ATOM again;
    ATOM other;
    ATOM hash_name;
    ATOM hash_only;
    UINT message;
    int i;
    WNDCLASSA wc;
    HWND window;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    first = 0;
    first = added("add", "SakeAtomTest");
    atom("add.again", GlobalAddAtomA("SakeAtomTest"));
    again = GlobalAddAtomA("SAKEATOMTEST");
    atom("add.case", again);
    SetLastError(MARK);
    atom("find", GlobalFindAtomA("sakeatomtest"));
    atom_name("name.64", first, 64);
    atom_name("name.exact", first, 13);
    atom_name("name.short", first, 12);
    atom_name("name.5", first, 5);
    atom_name("name.1", first, 1);
    atom_name("name.0", first, 0);
    SetLastError(MARK);
    result("delete.1", GlobalDeleteAtom(first));
    SetLastError(MARK);
    atom("find.after1", GlobalFindAtomA("SakeAtomTest"));
    SetLastError(MARK);
    result("delete.2", GlobalDeleteAtom(first));
    SetLastError(MARK);
    result("delete.3", GlobalDeleteAtom(first));
    SetLastError(MARK);
    atom("find.after3", GlobalFindAtomA("SakeAtomTest"));
    SetLastError(MARK);
    again = GlobalDeleteAtom(first);
    result("delete.4", again == first);
    result("delete.4.zero", again == 0);
    atom_name("name.deleted", first, 64);
    /* 消した番号は空き、後で足した別の名前が受け取りうる (他のプロセスの出し入れで変わる) ので、もう比べない。 */
    first = 0;

    reuse();

    integer("int.123", "#123");
    integer("int.0", "#0");
    integer("int.49151", "#49151");
    integer("int.49152", "#49152");
    integer("int.65535", "#65535");
    integer("int.65536", "#65536");
    hash_name = hash_prefixed_name("#12a", 4, "int.12a.is_string", "int.12a.add_error", "int.12a.name");
    hash_only = hash_prefixed_name("#", 1, "int.empty.is_string", "int.empty.add_error", "int.empty.name");
    integer("int.make7", NAME_ATOM(7));
    integer("int.make0", NAME_ATOM(0));
    integer("int.makeC000", NAME_ATOM(0xC000));
    SetLastError(MARK);
    atom("find.int", GlobalFindAtomA("#123"));
    atom_name("name.int.unadded", 77, 16);
    SetLastError(MARK);
    result("delete.int.unadded", GlobalDeleteAtom(77));

    other = added("empty", "");
    SetLastError(MARK);
    result("empty.delete", other != 0 ? GlobalDeleteAtom(other) : 0xFFFFu);
    for (i = 0; i < 255; i++) {
        text[i] = (char)('a' + i % 26);
    }
    text[255] = 0;
    other = added("long.255", text);
    if (other != 0) {
        atom_name("long.255", other, 300);
        GlobalDeleteAtom(other);
    }
    text[255] = 'z';
    text[256] = 0;
    added("long.256", text);
    added("null", NULL);

    first = GlobalAddAtomA("SakeMessage");
    SetLastError(MARK);
    message = RegisterWindowMessageA("SakeMessage");
    result("message.high", message >= 0xC000);
    put("message.error=");
    put_hex(GetLastError());
    put("\r\n");
    result("message.is_global", message == first);
    SetLastError(MARK);
    result("message.again", RegisterWindowMessageA("sakemessage") == message);
    SetLastError(MARK);
    result("message.empty", RegisterWindowMessageA(""));
    GlobalDeleteAtom(first);

    wc.style = 0;
    wc.proc = proc;
    wc.class_extra = 0;
    wc.window_extra = 0;
    wc.instance = GetModuleHandleA(NULL);
    wc.icon = NULL;
    wc.cursor = NULL;
    wc.background = NULL;
    wc.menu_name = NULL;
    wc.class_name = "SakeAtoms";
    line("class.ok", RegisterClassA(&wc) != 0);
    window = CreateWindowExA(0, "SakeAtoms", "atoms", 0x00CA0000u, 0, 0, 320, 240, NULL, NULL, wc.instance, NULL);
    line("window.ok", window != NULL);
    first = GlobalAddAtomA("SakePropAtom");
    SetLastError(MARK);
    result("prop.set", SetPropA(window, "SakeProp", (HANDLE)0x1111));
    SetLastError(MARK);
    result("prop.get", (DWORD)GetPropA(window, "SAKEPROP"));
    SetLastError(MARK);
    result("prop.set.again", SetPropA(window, "SakeProp", (HANDLE)0x2222));
    SetLastError(MARK);
    result("prop.get.again", (DWORD)GetPropA(window, "SakeProp"));
    SetLastError(MARK);
    result("prop.atom.set", SetPropA(window, NAME_ATOM(first), (HANDLE)0x3333));
    SetLastError(MARK);
    result("prop.atom.by_name", (DWORD)GetPropA(window, "SakePropAtom"));
    SetLastError(MARK);
    result("prop.atom.get", (DWORD)GetPropA(window, NAME_ATOM(first)));
    SetLastError(MARK);
    result("prop.missing", (DWORD)GetPropA(window, "SakeNoProp"));
    SetLastError(MARK);
    result("prop.int", SetPropA(window, NAME_ATOM(9), (HANDLE)0x4444));
    SetLastError(MARK);
    result("prop.int.get", (DWORD)GetPropA(window, NAME_ATOM(9)));
    SetLastError(MARK);
    result("prop.zero", SetPropA(window, "SakeZero", NULL));
    SetLastError(MARK);
    result("prop.zero.get", (DWORD)GetPropA(window, "SakeZero"));
    SetLastError(MARK);
    result("prop.remove", (DWORD)RemovePropA(window, "SakeProp"));
    SetLastError(MARK);
    result("prop.remove.again", (DWORD)RemovePropA(window, "SakeProp"));
    SetLastError(MARK);
    result("prop.get.removed", (DWORD)GetPropA(window, "SakeProp"));
    SetLastError(MARK);
    result("prop.remove.atom", (DWORD)RemovePropA(window, NAME_ATOM(first)));
    SetLastError(MARK);
    result("prop.null.set", SetPropA(NULL, "SakeProp", (HANDLE)1));
    SetLastError(MARK);
    result("prop.null.get", (DWORD)GetPropA(NULL, "SakeProp"));
    references("prop.refs.atom_removed", "SakePropAtom");
    references("prop.refs.removed", "SakeProp");
    references("prop.refs.zero", "SakeZero");
    SetPropA(window, "SakeOnce", (HANDLE)6);
    RemovePropA(window, "SakeOnce");
    references("prop.refs.set_remove", "SakeOnce");
    SetPropA(window, "SakeKept", (HANDLE)5);
    first = GlobalAddAtomA("SakeByAtom");
    SetPropA(window, NAME_ATOM(first), (HANDLE)9);
    SetPropA(window, "SakeTwice", (HANDLE)7);
    SetPropA(window, "SakeTwice", (HANDLE)8);
    line("destroy", (DWORD)DestroyWindow(window));
    references("prop.refs.destroyed", "SakeKept");
    references("prop.refs.twice_destroyed", "SakeTwice");
    references("prop.refs.atom_destroyed", "SakeByAtom");
    {
        HANDLE owner = CreateThread(NULL, 0, prop_owner, wc.instance, 0, NULL);
        DWORD code = 0xFFFFFFFFu;
        line("prop.owner.wait", WaitForSingleObject(owner, INFINITE));
        GetExitCodeThread(owner, &code);
        line("prop.owner.code", code);
        CloseHandle(owner);
    }
    references("prop.refs.thread_ended", "SakeThreadProp");
    /* 後の測定で再利用される番号を変えないよう、この参照は最後に放す。 */
    if (hash_name != 0) {
        GlobalDeleteAtom(hash_name);
    }
    if (hash_only != 0) {
        GlobalDeleteAtom(hash_only);
    }
    put("atoms: exit\r\n");
    ExitProcess(42);
}
