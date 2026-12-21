/*
 * メニューを作って項目を足し替える縦断シナリオ (user32 の CreateMenu・CreatePopupMenu・InsertMenuA・ModifyMenuA)。
 * AnimeGameSystem の体験版 (2199) は、「ファイル」のメニューの項目を番号で探して、作ったサブメニューの項目
 * (MF_POPUP) に ModifyMenuA で取り替え、作ったサブメニューへ InsertMenuA(メニュー, 位置, MF_BYPOSITION, 番号, 名前) と
 * InsertMenuA(メニュー, 位置, MF_BYPOSITION | MF_POPUP, サブメニュー, 名前) で項目を足す。
 *
 * 各呼び出しの前に最後のエラーを 1234 にして答えと最後のエラーを書き、後のメニューの全ての項目 (番号・状態・名前) を
 * サブメニューの中まで書く:
 * - 作る: どちらの関数も項目の無いメニュー。
 * - 差し込む: 位置 (先頭・途中・項目の数・範囲の外・-1)、番号 (サブメニューの中の番号、無い番号)、灰色・印・区切り、
 *   サブメニュー、壊れたメニュー、空の名前と NULL の名前。
 * - 取り替える: 名前から名前 (灰色・印のある項目の印は残るか)、名前からサブメニュー、サブメニューから名前 (前のサブメニューは
 *   壊れるか)、サブメニューから他のサブメニュー、同じサブメニューのまま名前だけ、サブメニューの中の番号、位置、無い番号と
 *   範囲の外の位置、取り替えて壊れたメニュー。
 */
#include "out.h"
#include "user.h"

IMPORT HMENU WINAPI CreateMenu(void);
IMPORT HMENU WINAPI CreatePopupMenu(void);
IMPORT BOOL WINAPI InsertMenuA(HMENU menu, UINT item, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT BOOL WINAPI ModifyMenuA(HMENU menu, UINT item, UINT flags, UINT_PTR id, LPCSTR name);
IMPORT HMENU WINAPI GetSubMenu(HMENU menu, int position);
IMPORT int WINAPI GetMenuItemCount(HMENU menu);
IMPORT UINT WINAPI GetMenuItemID(HMENU menu, int position);
IMPORT UINT WINAPI GetMenuState(HMENU menu, UINT item, UINT flags);
IMPORT int WINAPI GetMenuStringA(HMENU menu, UINT item, char *text, int size, UINT flags);

#define MARK 1234u
#define MF_GRAYED 0x0001u
#define MF_CHECKED 0x0008u
#define MF_POPUP 0x0010u
#define MF_BYPOSITION 0x0400u
#define MF_SEPARATOR 0x0800u

static void value(const char *name, DWORD got) {
    DWORD error = GetLastError();
    put(name);
    put("=");
    put_hex(got);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

static void dump(HMENU menu, int depth) {
    char text[32];
    int count = GetMenuItemCount(menu);
    int i;
    for (i = 0; i < count; i++) {
        HMENU sub = GetSubMenu(menu, i);
        int j;
        for (j = 0; j < depth; j++) {
            put("  ");
        }
        put("id=");
        put_hex(GetMenuItemID(menu, i));
        put(" state=");
        put_hex(GetMenuState(menu, (UINT)i, MF_BYPOSITION));
        text[0] = 0;
        put(" len=");
        put_hex((DWORD)GetMenuStringA(menu, (UINT)i, text, 32, MF_BYPOSITION));
        put(" text=");
        put(text);
        put("\r\n");
        if (sub != NULL) {
            dump(sub, depth + 1);
        }
    }
}

static void insert(const char *name, HMENU top, HMENU menu, UINT item, UINT flags, UINT_PTR id, LPCSTR text) {
    SetLastError(MARK);
    value(name, (DWORD)InsertMenuA(menu, item, flags, id, text));
    dump(top, 1);
}

static void modify(const char *name, HMENU top, HMENU menu, UINT item, UINT flags, UINT_PTR id, LPCSTR text) {
    SetLastError(MARK);
    value(name, (DWORD)ModifyMenuA(menu, item, flags, id, text));
    dump(top, 1);
}

/* 壊れたメニューの項目の数は -1。 */
static void count(const char *name, HMENU menu) {
    SetLastError(MARK);
    value(name, (DWORD)GetMenuItemCount(menu));
}

void entry(void) {
    HMENU top;
    HMENU sub;
    HMENU other;
    HMENU gone;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("menuedit: start\r\n");

    SetLastError(MARK);
    top = CreateMenu();
    value("create", top != NULL);
    count("create.count", top);
    SetLastError(MARK);
    sub = CreatePopupMenu();
    value("popup", sub != NULL);
    count("popup.count", sub);

    insert("insert.empty", top, top, 0, MF_BYPOSITION, 100, "one");
    insert("insert.first", top, top, 0, MF_BYPOSITION, 101, "zero");
    insert("insert.middle", top, top, 1, MF_BYPOSITION | MF_GRAYED, 102, "gray");
    insert("insert.count", top, top, 3, MF_BYPOSITION | MF_CHECKED, 103, "checked");
    insert("insert.over", top, top, 9, MF_BYPOSITION, 104, "over");
    insert("insert.last", top, top, 0xFFFFFFFFu, MF_BYPOSITION, 105, "last");
    insert("insert.separator", top, top, 1, MF_BYPOSITION | MF_SEPARATOR, 0, NULL);
    insert("insert.sub", top, sub, 0, MF_BYPOSITION, 200, "in sub");
    insert("insert.popup", top, top, 2, MF_BYPOSITION | MF_POPUP, (UINT_PTR)sub, "sub&1");
    insert("insert.command", top, top, 103, 0, 106, "before checked");
    insert("insert.command.sub", top, top, 200, 0, 201, "before in sub");
    insert("insert.command.none", top, top, 999, 0, 107, "none");

    modify("modify.text", top, top, 100, 0, 110, "one again");
    modify("modify.gray", top, top, 110, MF_GRAYED, 100, "one gray");
    modify("modify.ungray", top, top, 102, 0, 102, "not gray");
    modify("modify.uncheck", top, top, 103, 0, 103, "not checked");
    modify("modify.command.sub", top, top, 201, 0, 202, "changed in sub");
    other = CreateMenu();
    InsertMenuA(other, 0, MF_BYPOSITION, 300, "in other");
    modify("modify.popup", top, top, 101, MF_POPUP, (UINT_PTR)other, "other");
    modify("modify.position", top, top, 1, MF_BYPOSITION | MF_CHECKED, 111, "was separator");
    modify("modify.none", top, top, 999, 0, 112, "none");
    modify("modify.over", top, top, 99, MF_BYPOSITION, 113, "over");
    modify("modify.same", top, top, 0, MF_BYPOSITION | MF_POPUP, (UINT_PTR)other, "same");
    count("same.is", other);
    gone = CreatePopupMenu();
    InsertMenuA(gone, 0, MF_BYPOSITION, 400, "in new");
    modify("modify.replaced", top, top, 0, MF_BYPOSITION | MF_POPUP, (UINT_PTR)gone, "new");
    count("replaced.is", other);
    modify("modify.plain", top, top, 0, MF_BYPOSITION, 115, "plain");
    count("plain.is", gone);

    insert("insert.gone", top, other, 0, MF_BYPOSITION, 116, "gone");
    modify("modify.gone", top, other, 300, 0, 117, "gone");
    insert("insert.popup.gone", top, top, 0, MF_BYPOSITION | MF_POPUP, (UINT_PTR)other, "gone");
    insert("insert.empty.name", top, top, 0, MF_BYPOSITION, 118, "");
    insert("insert.null.name", top, top, 0, MF_BYPOSITION, 119, NULL);
    modify("modify.empty.name", top, top, 110, 0, 110, "");
    put("menuedit: end\r\n");
    ExitProcess(42);
}
