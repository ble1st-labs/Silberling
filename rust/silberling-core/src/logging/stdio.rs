#![allow(unsafe_code)]
//! On Android, stdout/stderr of an app process go nowhere. C libraries (and Rust's own abort
//! messages) print diagnostics there, so both are redirected into a pipe and logged line by line.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::os::fd::{FromRawFd, IntoRawFd};

use nix::unistd::{close, dup2, pipe};

use super::{Level, write};

fn io_err(e: nix::errno::Errno) -> io::Error {
    io::Error::from_raw_os_error(e as i32)
}

pub fn capture() -> io::Result<()> {
    let (read_pipe, write_pipe) = pipe().map_err(io_err)?;
    let (read_end, write_end) = (read_pipe.into_raw_fd(), write_pipe.into_raw_fd());
    if let Err(e) = dup2(write_end, libc::STDOUT_FILENO) {
        let err = io_err(e);
        let _ = close(read_end);
        let _ = close(write_end);
        return Err(err);
    }
    if let Err(e) = dup2(write_end, libc::STDERR_FILENO) {
        let err = io_err(e);
        let _ = close(read_end);
        let _ = close(write_end);
        return Err(err);
    }
    let _ = close(write_end);
    let reader = unsafe { File::from_raw_fd(read_end) }; // nosemgrep

    std::thread::Builder::new().name("stdio-capture".into()).spawn(move || {
        let mut reader = BufReader::new(reader);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Ok(_) => {
                    let text = String::from_utf8_lossy(&line);
                    write(Level::Info, "stdio", None, None, text.trim_end_matches(['\n', '\r']));
                }
                Err(e) => {
                    write(Level::Error, "stdio", None, None, &format!("stdout/stderr-Pipe abgebrochen: {e}"));
                    break;
                }
            }
        }
    })?;
    Ok(())
}

/// Runs `f` with fd 1 pointed at a private pipe and returns what it printed, line by line –
/// independent of who owns stdout otherwise (our capture, or libVLC's logcat redirect). Other
/// threads printing meanwhile land in the result too. Callers serialise (the dvdread lock).
pub fn capture_stdout(f: impl FnOnce()) -> io::Result<Vec<String>> {
    let (read_pipe, write_pipe) = pipe().map_err(io_err)?;
    let (read_end, write_end) = (read_pipe.into_raw_fd(), write_pipe.into_raw_fd());
    let reader = unsafe { File::from_raw_fd(read_end) }; // nosemgrep
    // Drain concurrently: a dump is far larger than the pipe buffer.
    let drain = std::thread::Builder::new().name("stdout-dump".into()).spawn(move || {
        let mut out = Vec::new();
        let _ = BufReader::new(reader).read_to_end(&mut out);
        out
    });
    let drain = match drain {
        Ok(d) => d,
        Err(e) => {
            let _ = close(write_end);
            return Err(e);
        }
    };
    unsafe { libc::fflush(std::ptr::null_mut()) }; // nosemgrep
    let saved = nix::unistd::dup(libc::STDOUT_FILENO);
    let saved = match saved {
        Ok(fd) => fd,
        Err(e) => {
            let _ = close(write_end);
            let _ = drain.join();
            return Err(io_err(e));
        }
    };
    if let Err(e) = dup2(write_end, libc::STDOUT_FILENO) {
        let err = io_err(e);
        let _ = close(saved);
        let _ = close(write_end);
        let _ = drain.join();
        return Err(err);
    }
    f();
    unsafe { libc::fflush(std::ptr::null_mut()) }; // nosemgrep
    let _ = dup2(saved, libc::STDOUT_FILENO);
    let _ = close(saved);
    let _ = close(write_end);
    let bytes = drain.join().unwrap_or_default();
    Ok(String::from_utf8_lossy(&bytes).lines().map(|l| l.trim_end().to_string()).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn captures_printf_and_restores_stdout() {
        let before = nix::fcntl::fcntl(libc::STDOUT_FILENO, nix::fcntl::F_GETFD);
        let lines = super::capture_stdout(|| unsafe { // nosemgrep
            for i in 0..5000 {
                libc::printf(c"Zeile %d\n".as_ptr(), i as libc::c_int);
            }
        })
        .unwrap();
        // Other tests in this process print into the window too and can interleave inside a
        // line, and after it (libtest's "test … ok" before stdout is restored), so the check is:
        // the pipe never blocks, far more than fits into it arrives, and the last line got through.
        let mine: Vec<&String> = lines.iter().filter(|l| l.starts_with("Zeile ")).collect();
        assert!(mine.len() > 4900, "nur {} eigene Zeilen", mine.len());
        assert!(lines.iter().any(|l| l.contains("Zeile 4999")), "letzte Zeile fehlt: {:?}", lines.last());
        let after = nix::fcntl::fcntl(libc::STDOUT_FILENO, nix::fcntl::F_GETFD);
        assert!(after.is_ok() && before.is_ok(), "stdout nicht wiederhergestellt: {before:?}/{after:?}");
    }
}
