// Copyright 2026 Renato Cavalcanti
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Starts a program on a terminal as its own responsible process for the macOS privacy checks.

use std::collections::BTreeMap;
use std::env;
use std::ffi::{CString, OsStr, OsString};
use std::fs::OpenOptions;
use std::io;
use std::mem;
use std::os::raw::{c_char, c_int};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{self, Child, Stdio};
use std::ptr;

use portable_pty::CommandBuilder;

/// The signals the program starts with at their default action.
const DEFAULT_SIGNALS: [c_int; 6] = [
    libc::SIGCHLD,
    libc::SIGHUP,
    libc::SIGINT,
    libc::SIGQUIT,
    libc::SIGTERM,
    libc::SIGALRM,
];

unsafe extern "C" {
    /// Makes the process that `attr` spawns responsible for itself when `disclaim` is 1.
    fn responsibility_spawnattrs_setdisclaim(
        attr: *mut libc::posix_spawnattr_t,
        disclaim: c_int,
    ) -> c_int;

    /// Keeps the descriptor `fd` open in the process that `actions` spawn.
    fn posix_spawn_file_actions_addinherit_np(
        actions: *mut libc::posix_spawn_file_actions_t,
        fd: c_int,
    ) -> c_int;
}

/// Runs `command` as its own responsible process, in a new session with the terminal `tty` as its controlling terminal and standard streams.
pub fn spawn(command: &CommandBuilder, tty: &Path) -> Result<Child, String> {
    let args = command.get_argv();
    let name = args.first().ok_or("the command has no program")?;
    let dir = Path::new(command.get_cwd().ok_or("the command has no folder")?);

    let program = resolve(name, command.get_env("PATH"), dir)?;
    let exec = Exec::new(&program, args, &environment(command))
        .map_err(|error| format!("{}: {error}", program.display()))?;

    let terminal = OpenOptions::new()
        .read(true)
        .write(true)
        .custom_flags(libc::O_NOCTTY)
        .open(tty)
        .map_err(|error| format!("{}: {error}", tty.display()))?;
    let output = terminal.try_clone().map_err(|error| error.to_string())?;
    let errors = terminal.try_clone().map_err(|error| error.to_string())?;

    let mut child = process::Command::new(&program);
    child
        .current_dir(dir)
        .stdin(Stdio::from(terminal))
        .stdout(Stdio::from(output))
        .stderr(Stdio::from(errors));

    unsafe {
        child.pre_exec(move || {
            for signal in DEFAULT_SIGNALS {
                libc::signal(signal, libc::SIG_DFL);
            }

            let empty: libc::sigset_t = mem::zeroed();
            libc::sigprocmask(libc::SIG_SETMASK, &empty, ptr::null_mut());

            if libc::setsid() == -1 {
                return Err(io::Error::last_os_error());
            }

            if libc::ioctl(0, libc::TIOCSCTTY as _, 0) == -1 {
                return Err(io::Error::last_os_error());
            }

            Err(exec.run())
        });
    }

    child
        .spawn()
        .map_err(|error| format!("{}: {error}", program.display()))
}

/// The path of `name`: `name` in `dir` when it holds a slash, or the first executable `name` in the folders of `path_var`.
fn resolve(name: &OsStr, path_var: Option<&OsStr>, dir: &Path) -> Result<PathBuf, String> {
    if name.as_bytes().contains(&b'/') {
        return Ok(dir.join(name));
    }

    env::split_paths(path_var.unwrap_or_default())
        .map(|folder| dir.join(folder).join(name))
        .find(|candidate| is_executable(candidate))
        .ok_or_else(|| format!("{} is not on the PATH", name.to_string_lossy()))
}

/// Whether `path` is a file with an execute bit set.
fn is_executable(path: &Path) -> bool {
    path.metadata()
        .is_ok_and(|metadata| metadata.is_file() && metadata.permissions().mode() & 0o111 != 0)
}

/// The environment of `command`, with `SHELL` set to its shell when the environment lacks it.
fn environment(command: &CommandBuilder) -> BTreeMap<OsString, OsString> {
    let mut env: BTreeMap<OsString, OsString> = command
        .iter_full_env_as_str()
        .map(|(key, value)| (key.into(), value.into()))
        .collect();

    env.entry("SHELL".into())
        .or_insert_with(|| command.get_shell().into());
    env
}

/// A `posix_spawn` call that replaces the calling process with a program that is responsible for itself.
struct Exec {
    program: CString,
    _args: Vec<CString>,
    _env: Vec<CString>,
    argv: Vec<*mut c_char>,
    envp: Vec<*mut c_char>,
    attr: libc::posix_spawnattr_t,
    actions: libc::posix_spawn_file_actions_t,
}

unsafe impl Send for Exec {}
unsafe impl Sync for Exec {}

impl Exec {
    /// The call that runs `program` with `args` and `env`, and keeps only the standard streams open.
    fn new(
        program: &Path,
        args: &[OsString],
        env: &BTreeMap<OsString, OsString>,
    ) -> io::Result<Exec> {
        let args = args
            .iter()
            .map(|arg| c_string(arg))
            .collect::<io::Result<Vec<_>>>()?;

        let env = env
            .iter()
            .map(|(key, value)| {
                let mut pair = key.clone();
                pair.push("=");
                pair.push(value);
                c_string(&pair)
            })
            .collect::<io::Result<Vec<_>>>()?;

        let mut exec = Exec {
            program: c_string(program.as_os_str())?,
            argv: pointers(&args),
            envp: pointers(&env),
            _args: args,
            _env: env,
            attr: ptr::null_mut(),
            actions: ptr::null_mut(),
        };

        let flags = libc::POSIX_SPAWN_SETEXEC | libc::POSIX_SPAWN_CLOEXEC_DEFAULT;

        unsafe {
            check(libc::posix_spawnattr_init(&mut exec.attr))?;
            check(libc::posix_spawn_file_actions_init(&mut exec.actions))?;
            check(libc::posix_spawnattr_setflags(&mut exec.attr, flags as _))?;
            check(responsibility_spawnattrs_setdisclaim(&mut exec.attr, 1))?;

            for fd in 0..=2 {
                check(posix_spawn_file_actions_addinherit_np(
                    &mut exec.actions,
                    fd,
                ))?;
            }
        }

        Ok(exec)
    }

    /// Replaces the calling process with the program, or returns why it cannot.
    fn run(&self) -> io::Error {
        let code = unsafe {
            libc::posix_spawn(
                ptr::null_mut(),
                self.program.as_ptr(),
                &self.actions,
                &self.attr,
                self.argv.as_ptr(),
                self.envp.as_ptr(),
            )
        };

        io::Error::from_raw_os_error(code)
    }
}

impl Drop for Exec {
    fn drop(&mut self) {
        unsafe {
            if !self.attr.is_null() {
                libc::posix_spawnattr_destroy(&mut self.attr);
            }
            if !self.actions.is_null() {
                libc::posix_spawn_file_actions_destroy(&mut self.actions);
            }
        }
    }
}

/// `text` as a C string.
fn c_string(text: &OsStr) -> io::Result<CString> {
    CString::new(text.as_bytes())
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))
}

/// The pointers to `strings`, followed by a null pointer.
fn pointers(strings: &[CString]) -> Vec<*mut c_char> {
    strings
        .iter()
        .map(|string| string.as_ptr().cast_mut())
        .chain([ptr::null_mut()])
        .collect()
}

/// The error of the `posix_spawn` function result `code`, if any.
fn check(code: c_int) -> io::Result<()> {
    match code {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code)),
    }
}
