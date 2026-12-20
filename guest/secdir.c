/*
 * CreateDirectoryA にセキュリティ属性を渡す縦断シナリオ (古いゲームは nLength を 4 にした、記述子の無い
 * SECURITY_ATTRIBUTES で "C:" などを作ろうとする)。
 *
 * - <名前>: 答えと最後のエラー (呼ぶ前に 0x1234 を置く)。作ったディレクトリは RemoveDirectoryA で消す。
 * - 長さ 4・0・12・100 と継ぐ旗の、記述子の無い属性で新しい名前を作る。既にある名前、"C:"、"C:\"。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"
#include "win.h"

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} Security;

static void make(const char *name, const char *path, DWORD length, BOOL inherit) {
    Security security;
    security.length = length;
    security.descriptor = NULL;
    security.inherit = inherit;
    SetLastError(0x1234u);
    put(name);
    put(CreateDirectoryA(path, (void *)&security) ? " ok" : " fail");
    line(" error", GetLastError());
}

static void unmake(const char *name, const char *path) {
    SetLastError(0x1234u);
    put(name);
    put(RemoveDirectoryA(path) ? " ok" : " fail");
    line(" error", GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("secdir: start\r\n");
    make("len4", "secdir_a", 4, FALSE);
    make("len4.again", "secdir_a", 4, FALSE);
    unmake("len4.rm", "secdir_a");
    make("len0", "secdir_b", 0, FALSE);
    unmake("len0.rm", "secdir_b");
    make("len12", "secdir_c", 12, FALSE);
    unmake("len12.rm", "secdir_c");
    make("len12.inherit", "secdir_d", 12, TRUE);
    unmake("len12.inherit.rm", "secdir_d");
    make("len100", "secdir_e", 100, FALSE);
    unmake("len100.rm", "secdir_e");
    make("drive", "C:", 4, FALSE);
    make("root", "C:\\", 4, FALSE);
    make("missing_parent", "secdir_none\\sub", 4, FALSE);
    put("secdir: exit\r\n");
    ExitProcess(42);
}
