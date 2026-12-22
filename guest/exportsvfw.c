/*
 * 体験版 9ecfad46086a (吉里吉里2) が遅延読み込みで使う msvfw32.dll の export する名前を書くゲスト。書き方は guest/exports.c と同じ
 * (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsvfw"
static const char *const dlls[] = {
    "msvfw32.dll",
};
#include "exports.c"
