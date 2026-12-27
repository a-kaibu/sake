//! `strerror` と `perror` の文。

/// `errno` の番号の順の文 (macOS の答え、kikizake の組 dynamic)。
const MESSAGES: [&str; 108] = [
    "Undefined error: 0",
    "Operation not permitted",
    "No such file or directory",
    "No such process",
    "Interrupted system call",
    "Input/output error",
    "Device not configured",
    "Argument list too long",
    "Exec format error",
    "Bad file descriptor",
    "No child processes",
    "Resource deadlock avoided",
    "Cannot allocate memory",
    "Permission denied",
    "Bad address",
    "Block device required",
    "Resource busy",
    "File exists",
    "Cross-device link",
    "Operation not supported by device",
    "Not a directory",
    "Is a directory",
    "Invalid argument",
    "Too many open files in system",
    "Too many open files",
    "Inappropriate ioctl for device",
    "Text file busy",
    "File too large",
    "No space left on device",
    "Illegal seek",
    "Read-only file system",
    "Too many links",
    "Broken pipe",
    "Numerical argument out of domain",
    "Result too large",
    "Resource temporarily unavailable",
    "Operation now in progress",
    "Operation already in progress",
    "Socket operation on non-socket",
    "Destination address required",
    "Message too long",
    "Protocol wrong type for socket",
    "Protocol not available",
    "Protocol not supported",
    "Socket type not supported",
    "Operation not supported",
    "Protocol family not supported",
    "Address family not supported by protocol family",
    "Address already in use",
    "Can't assign requested address",
    "Network is down",
    "Network is unreachable",
    "Network dropped connection on reset",
    "Software caused connection abort",
    "Connection reset by peer",
    "No buffer space available",
    "Socket is already connected",
    "Socket is not connected",
    "Can't send after socket shutdown",
    "Too many references: can't splice",
    "Operation timed out",
    "Connection refused",
    "Too many levels of symbolic links",
    "File name too long",
    "Host is down",
    "No route to host",
    "Directory not empty",
    "Too many processes",
    "Too many users",
    "Disc quota exceeded",
    "Stale NFS file handle",
    "Too many levels of remote in path",
    "RPC struct is bad",
    "RPC version wrong",
    "RPC prog. not avail",
    "Program version wrong",
    "Bad procedure for program",
    "No locks available",
    "Function not implemented",
    "Inappropriate file type or format",
    "Authentication error",
    "Need authenticator",
    "Device power is off",
    "Device error",
    "Value too large to be stored in data type",
    "Bad executable (or shared library)",
    "Bad CPU type in executable",
    "Shared library version mismatch",
    "Malformed Mach-o file",
    "Operation canceled",
    "Identifier removed",
    "No message of desired type",
    "Illegal byte sequence",
    "Attribute not found",
    "Bad message",
    "EMULTIHOP (Reserved)",
    "No message available on STREAM",
    "ENOLINK (Reserved)",
    "No STREAM resources",
    "Not a STREAM",
    "Protocol error",
    "STREAM ioctl timeout",
    "Operation not supported on socket",
    "Policy not found",
    "State not recoverable",
    "Previous owner died",
    "Interface output queue is full",
    "Capabilities insufficient",
];

/// `strerror(number)` の文と、番号が表に無いか (そのとき `errno` は EINVAL)。
#[derive(Debug, PartialEq, Eq)]
pub struct Message {
    /// 文。終わりの 0 は含まない。
    pub text: Vec<u8>,
    /// 表に無い番号。
    pub unknown: bool,
}

/// `number` の文。
///
/// # 契約
/// - 後: 表の番号はその文、他は番号を入れた "Unknown error" の文 @test(every_number_has_a_message)
#[must_use]
pub fn message(number: i32) -> Message {
    match usize::try_from(number).ok().and_then(|at| MESSAGES.get(at)) {
        Some(known) => Message { text: known.as_bytes().to_vec(), unknown: false },
        None => Message { text: format!("Unknown error: {number}").into_bytes(), unknown: true },
    }
}

/// `perror(prefix)` が標準エラー出力に書く行。
///
/// # 契約
/// - 後: 空でない `prefix` があれば、その後に ": " と文と改行、無ければ文と改行 @test(a_prefix_comes_before_the_message)
#[must_use]
pub fn line(prefix: Option<&[u8]>, message: &Message) -> Vec<u8> {
    let mut line = Vec::new();
    if let Some(prefix) = prefix.filter(|prefix| !prefix.is_empty()) {
        line.extend_from_slice(prefix);
        line.extend_from_slice(b": ");
    }
    line.extend_from_slice(&message.text);
    line.push(b'\n');
    line
}

#[cfg(test)]
mod tests;
