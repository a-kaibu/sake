#include "internal.h"

/* ---- 合図 (signal・raise)、異常な終わり (abort・_amsg_exit) ------------------------------------ */

/* Windows の msvcrt と同じく、SIGINT・SIGBREAK・SIGABRT・SIGTERM の関数はプロセスに一つ、SIGFPE・
 * SIGILL・SIGSEGV の関数はスレッドごと (新しいスレッドは SIG_DFL から)。raise は関数を SIG_DFL に
 * 戻してから呼ぶ (SIGFPE には二つ目の引数 _FPE_EXPLICITGEN)。SIG_DFL の合図はプロセスを 3 で終える。
 * SIGINT か SIGBREAK に初めて関数を置くとき、コンソールの制御の知らせを SetConsoleCtrlHandler で
 * 受ける (sake はコンソールの出来事を起こさないので、知らせは来ない)。 */

#define SIGINT 2
#define SIGILL 4
#define SIGFPE 8
#define SIGSEGV 11
#define SIGTERM 15
#define SIGBREAK 21
#define SIGABRT 22
#define SIG_DFL ((Handler)0)
#define SIG_IGN ((Handler)1)
#define SIG_SGE ((Handler)3)
#define SIG_ACK ((Handler)4)
#define SIG_ERR ((Handler)-1)
#define FPE_EXPLICITGEN 0x8C

/* 実行時のエラーの文の番号 (msvcrt の _RT_*)。 */
#define RT_CRNL 252
#define RT_BANNER 255

/* __set_app_type の値。 */
#define CONSOLE_APP 1


static Handler interrupt_action;
static Handler break_action;
static Handler abort_action;
static Handler terminate_action;
static int console_handler_set;

/* コンソールの制御の知らせを受ける関数 (sake では呼ばれない。Windows の msvcrt と同じく、置いた
 * 関数を SIG_DFL に戻してから呼ぶ)。 */
static BOOL WINAPI console_event(DWORD event) {
    Handler *slot = event == 0 ? &interrupt_action : &break_action;
    Handler action = *slot;
    if (event > 1 || action == SIG_DFL) {
        return FALSE;
    }
    if (action != SIG_IGN) {
        *slot = SIG_DFL;
        action(event == 0 ? SIGINT : SIGBREAK);
    }
    return TRUE;
}

/* 合図の関数を置く所。知らない合図なら NULL。 */
static Handler *action_of(int number) {
    ThreadData *data;
    switch (number) {
    case SIGINT:
        return &interrupt_action;
    case SIGBREAK:
        return &break_action;
    case SIGABRT:
        return &abort_action;
    case SIGTERM:
        return &terminate_action;
    case SIGFPE:
        data = thread_data();
        return &data->actions[ACTION_FPE];
    case SIGILL:
        data = thread_data();
        return &data->actions[ACTION_ILL];
    case SIGSEGV:
        data = thread_data();
        return &data->actions[ACTION_SEGV];
    default:
        return NULL;
    }
}

Handler signal(int number, Handler action) {
    Handler *slot;
    Handler old;
    /* Windows の msvcrt は、扱わない番号と動作で SIG_ERR を返すが errno を変えない (guest/signal.golden)。 */
    if (action == SIG_ACK || action == SIG_SGE) {
        return SIG_ERR;
    }
    slot = action_of(number);
    if (slot == NULL) {
        return SIG_ERR;
    }
    if ((number == SIGINT || number == SIGBREAK) && !console_handler_set) {
        if (!SetConsoleCtrlHandler((LPVOID)console_event, TRUE)) {
            thread_data()->os_error = GetLastError();
            set_errno(EINVAL);
            return SIG_ERR;
        }
        console_handler_set = 1;
    }
    old = *slot;
    *slot = action;
    if (number == SIGILL) {
        thread_data()->actions[ACTION_PRIVILEGED] = action;
    }
    return old;
}

int raise(int number) {
    Handler *slot = action_of(number);
    Handler action;
    if (slot == NULL) {
        invalid_parameter();
        return -1;
    }
    action = *slot;
    if (action == SIG_IGN) {
        return 0;
    }
    if (action == SIG_DFL) {
        ExitProcess(3);
    }
    /* Windows の msvcrt は、SIGILL と SIGSEGV の所に、隠した NULL をそのまま残す (guest/crtexcept.golden の raised の行)。 */
    *slot = number == SIGILL || number == SIGSEGV ? (Handler)EncodePointer(NULL) : SIG_DFL;
    if (number == SIGFPE) {
        ((void(__cdecl *)(int, int))(void *)action)(SIGFPE, FPE_EXPLICITGEN);
    } else {
        action(number);
    }
    return 0;
}

/* 実行時のエラーの文 (msvcrt の _NMSG_WRITE)。コンソールのアプリケーションは標準エラーへ書く。 */
static void write_message(int number) {
    const char *text;
    DWORD written = 0;
    switch (number) {
    case 31:
        text = "R6031\r\n- Attempt to initialize the CRT more than once.\nThis indicates a bug in your application.\r\n";
        break;
    case RT_CRNL:
        text = "\r\n";
        break;
    case RT_BANNER:
        text = "runtime error ";
        break;
    default:
        CrtUnsupported("_amsg_exit", "測っていない実行時のエラーの番号");
        return;
    }
    if (app_type != CONSOLE_APP) {
        CrtUnsupported("_amsg_exit", "コンソールでないアプリケーションの実行時のエラーの窓");
        return;
    }
    WriteFile(GetStdHandle(STD_ERROR_HANDLE), text, (DWORD)strlen(text), &written, NULL);
}

/* Windows の msvcrt の abort は文を書かない (guest/abort.stderr は空)。 */
void abort(void) {
    raise(SIGABRT);
    ExitProcess(3);
}

void _amsg_exit(int number) {
    if (app_type == CONSOLE_APP) {
        write_message(RT_CRNL);
        write_message(RT_BANNER);
    }
    write_message(number);
    ExitProcess(255);
}

/* 起動の部品の __except の式: SEH の例外を signal の合図にする。置いた関数が無ければ 0 で、例外は外へ探し続ける。 */

/* 例外の番号と、それを受ける合図の関数を置く所 (ThreadData の actions の番号) と、SIGFPE の二つ目の引数 (float.h の _FPE_*)。 */
static const struct {
    DWORD code;
    int action;
    int detail;
} signalled[] = {
    {0xC0000005u, ACTION_SEGV, 0},      {0xC000001Du, ACTION_ILL, 0},       {0xC0000096u, ACTION_PRIVILEGED, 0},
    {0xC000008Du, ACTION_FPE, 0x82},    {0xC000008Eu, ACTION_FPE, 0x83},    {0xC000008Fu, ACTION_FPE, 0x86},
    {0xC0000090u, ACTION_FPE, 0x81},    {0xC0000091u, ACTION_FPE, 0x84},    {0xC0000092u, ACTION_FPE, 0x8A},
    {0xC0000093u, ACTION_FPE, 0x85},
};

int _XcptFilter(DWORD code, ExceptionPointers *pointers) {
    ThreadData *data = thread_data();
    size_t i;
    for (i = 0; i < sizeof signalled / sizeof signalled[0]; i++) {
        Handler *slot = &data->actions[signalled[i].action];
        Handler action = *slot;
        void *before;
        if (signalled[i].code != code) {
            continue;
        }
        if (action == SIG_DFL) {
            return CONTINUE_SEARCH_FILTER;
        }
        if (action == SIG_IGN) {
            return CONTINUE_EXECUTION_FILTER;
        }
        before = data->pointers;
        data->pointers = pointers;
        *slot = SIG_DFL;
        if (signalled[i].action == ACTION_FPE) {
            ((void(__cdecl *)(int, int))(void *)action)(SIGFPE, signalled[i].detail);
        } else {
            action(signalled[i].action == ACTION_SEGV ? SIGSEGV : SIGILL);
        }
        data->pointers = before;
        return CONTINUE_EXECUTION_FILTER;
    }
    return CONTINUE_SEARCH_FILTER;
}
