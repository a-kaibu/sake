/* ---- 命令の解釈系で動かす子プロセス (system・_popen・_pclose) ------------------------------- */

typedef struct {
    DWORD size;
    char *reserved;
    char *desktop;
    char *title;
    DWORD x, y, x_size, y_size, x_chars, y_chars, fill;
    DWORD flags;
    unsigned short show;
    unsigned short reserved_size;
    unsigned char *reserved_data;
    HANDLE input;
    HANDLE output;
    HANDLE error;
} ProcessStartup;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} ProcessMade;

typedef struct {
    DWORD length;
    void *descriptor;
    BOOL inherit;
} InheritAttributes;

#define USE_STD_HANDLES 0x100u
#define HANDLE_INHERIT 1u

IMPORT BOOL WINAPI CreateProcessA(const char *image, char *command, void *process, void *thread, BOOL inherit, DWORD flags,
                                  void *environment, const char *directory, ProcessStartup *startup, ProcessMade *made);
IMPORT BOOL WINAPI CreatePipe(HANDLE *read, HANDLE *write, InheritAttributes *attributes, DWORD size);
IMPORT BOOL WINAPI SetHandleInformation(HANDLE handle, DWORD mask, DWORD flags);
IMPORT DWORD WINAPI WaitForSingleObject(HANDLE handle, DWORD milliseconds);
IMPORT BOOL WINAPI GetExitCodeProcess(HANDLE process, DWORD *code);

/* _popen で作った流れの番号ごとの子プロセス (無ければ NULL)。 */
static HANDLE piped_processes[FD_LIMIT];

/* "comspec /c command" の一行を作る。解放は呼ぶ側。 */
static char *shell_line(const char *shell, const char *command) {
    size_t shell_length = strlen(shell);
    size_t command_length = strlen(command);
    char *line = (char *)malloc(shell_length + command_length + 5);
    if (line == NULL) {
        set_errno(ENOMEM);
        return NULL;
    }
    memcpy(line, shell, shell_length);
    memcpy(line + shell_length, " /c ", 4);
    memcpy(line + shell_length + 4, command, command_length + 1);
    return line;
}

/* COMSPEC の解釈系で command を動かす。COMSPEC が無いかその実行ファイルが無ければ cmd.exe を探す。失敗は errno と 0。 */
static int start_shell(const char *command, BOOL inherit, ProcessStartup *startup, ProcessMade *made) {
    const char *shell = getenv("COMSPEC");
    int attempt;
    for (attempt = 0; attempt < 2; attempt++) {
        const char *name = attempt == 0 ? shell : "cmd.exe";
        char *line;
        BOOL started;
        DWORD error;
        if (name == NULL) {
            continue;
        }
        line = shell_line(name, command);
        if (line == NULL) {
            return 0;
        }
        started = CreateProcessA(attempt == 0 ? name : NULL, line, NULL, NULL, inherit, 0, NULL, NULL, startup, made);
        error = started ? 0 : GetLastError();
        free(line);
        if (started) {
            return 1;
        }
        map_os_error(error);
        if (*_errno() != ENOENT && *_errno() != EACCES) {
            return 0;
        }
    }
    return 0;
}

static void child_startup(ProcessStartup *startup) {
    memset(startup, 0, sizeof(*startup));
    startup->size = sizeof(*startup);
}

int system(const char *command) {
    ProcessStartup startup;
    ProcessMade made;
    DWORD code = 0;
    if (command == NULL) {
        const char *shell = getenv("COMSPEC");
        return shell != NULL && _access(shell, 0) == 0;
    }
    child_startup(&startup);
    if (!start_shell(command, TRUE, &startup, &made)) {
        return -1;
    }
    CloseHandle(made.thread);
    WaitForSingleObject(made.process, INFINITE);
    GetExitCodeProcess(made.process, &code);
    CloseHandle(made.process);
    return (int)code;
}

FILE *_popen(const char *command, const char *mode) {
    InheritAttributes inherit = {sizeof(InheritAttributes), NULL, TRUE};
    ProcessStartup startup;
    ProcessMade made;
    HANDLE read_end;
    HANDLE write_end;
    HANDLE ours;
    HANDLE theirs;
    FILE *stream;
    int reading;
    int text;
    int fd;
    if (command == NULL || mode == NULL) {
        invalid_parameter();
        return NULL;
    }
    while (*mode == ' ') {
        mode++;
    }
    if (*mode != 'r' && *mode != 'w') {
        invalid_parameter();
        return NULL;
    }
    reading = *mode++ == 'r';
    while (*mode == ' ') {
        mode++;
    }
    if (*mode != 0 && *mode != 't' && *mode != 'b') {
        invalid_parameter();
        return NULL;
    }
    text = *mode == 't' || (*mode == 0 && _fmode != O_BINARY);
    if (!CreatePipe(&read_end, &write_end, &inherit, 0)) {
        map_os_error(GetLastError());
        return NULL;
    }
    ours = reading ? read_end : write_end;
    theirs = reading ? write_end : read_end;
    SetHandleInformation(ours, HANDLE_INHERIT, 0);
    child_startup(&startup);
    startup.flags = USE_STD_HANDLES;
    startup.input = reading ? GetStdHandle(STD_INPUT_HANDLE) : theirs;
    startup.output = reading ? theirs : GetStdHandle(STD_OUTPUT_HANDLE);
    startup.error = GetStdHandle(STD_ERROR_HANDLE);
    if (!start_shell(command, TRUE, &startup, &made)) {
        CloseHandle(read_end);
        CloseHandle(write_end);
        return NULL;
    }
    CloseHandle(theirs);
    CloseHandle(made.thread);
    fd = fd_take();
    if (fd < 0) {
        CloseHandle(ours);
        CloseHandle(made.process);
        return NULL;
    }
    fds[fd].handle = ours;
    fds[fd].flags = (unsigned char)(FOPEN | FPIPE | (text ? FTEXT : 0));
    stream = _fdopen(fd, reading ? (text ? "rt" : "rb") : (text ? "wt" : "wb"));
    if (stream == NULL) {
        close_fd(fd);
        CloseHandle(made.process);
        return NULL;
    }
    piped_processes[fd] = made.process;
    return stream;
}

int _pclose(FILE *stream) {
    HANDLE process;
    DWORD code = 0;
    int fd;
    if (stream == NULL) {
        invalid_parameter();
        return -1;
    }
    fd = stream->_file;
    if (fd < 0 || fd >= FD_LIMIT || piped_processes[fd] == NULL) {
        set_errno(EBADF);
        return -1;
    }
    process = piped_processes[fd];
    piped_processes[fd] = NULL;
    fclose(stream);
    if (WaitForSingleObject(process, INFINITE) != 0 || !GetExitCodeProcess(process, &code)) {
        map_os_error(GetLastError());
        CloseHandle(process);
        return -1;
    }
    CloseHandle(process);
    return (int)code;
}
