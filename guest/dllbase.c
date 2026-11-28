/*
 * DLL の縦断シナリオの下の DLL (dllbase.dll)。初期化の関数 (DllMain) と実行ファイルの TLS の関数が
 * 呼ばれた順を、呼んだスレッドの ID とともに記録する (note)。実行ファイルと dllmod.dll が import する。
 * プロセスの終わり (DLL_PROCESS_DETACH) では、知らせを受けたことをその場で標準出力へ書く。
 */
#include "out.h"

#define LOG_MAX 64

static DWORD log_who[LOG_MAX];
static DWORD log_reason[LOG_MAX];
static DWORD log_thread[LOG_MAX];
static DWORD log_used;
static DWORD attach_reserved;
static LPVOID attach_base;

/* 記録する。who は知らせを受けたもの ('B' が dllbase、'M' が dllmod、'T' が実行ファイルの TLS)。 */
void note(DWORD who, DWORD reason) {
    if (log_used < LOG_MAX) {
        log_who[log_used] = who;
        log_reason[log_used] = reason;
        log_thread[log_used] = GetCurrentThreadId();
        log_used++;
    }
}

DWORD log_count(void) {
    return log_used;
}

/* i 番目の記録 (who << 16 | reason) と、そのスレッド ID。 */
DWORD log_entry(DWORD i, DWORD *thread) {
    *thread = log_thread[i];
    return (log_who[i] << 16) | log_reason[i];
}

/* 初期化の関数が受け取った三つ目の引数が NULL でなかったか。 */
DWORD base_reserved(void) {
    return attach_reserved;
}

/* 初期化の関数が受け取ったイメージの基底。 */
LPVOID base_handle(void) {
    return attach_base;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    if (reason == 1) {
        attach_reserved = reserved != NULL;
        attach_base = base;
    }
    if (reason == 0) {
        out = GetStdHandle(STD_OUTPUT_HANDLE);
        line("detach.dllbase", reason);
        line("detach.dllbase.reserved", reserved != NULL);
    } else {
        note('B', reason);
    }
    return TRUE;
}
