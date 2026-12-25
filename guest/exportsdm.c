/*
 * 体験版 b502b06fe9f1 (QLIE) が後から読み込む、sake が関数を持たないシステムの DLL の export する名前を書くゲスト。書き方は
 * guest/exports.c と同じ (guest/exports.golden と合わせて GetProcAddress の在る名前の表になる)。
 */
#define EXPORTS_NAME "exportsdm"
static const char *const dlls[] = {
    "msdmo.dll", "ksuser.dll", "ksproxy.ax", "olepro32.dll",
};
#include "exports.c"
