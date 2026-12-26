use super::*;
use std::{
    io::Write,
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    time::Instant,
};
use windows_sys::Win32::System::{
    JobObjects::*, SystemInformation::GetSystemDirectoryW,
    SystemServices::JOB_OBJECT_MSG_ACTIVE_PROCESS_ZERO, Threading::*, IO::*,
};

pub fn owned(h: HANDLE) -> Result<OwnedHandle> {
    if h.is_null() || h == INVALID_HANDLE_VALUE {
        return Err(std::io::Error::last_os_error().into());
    }
    Ok(unsafe { OwnedHandle::from_raw_handle(h) })
}
pub fn check(ok: i32) -> Result<()> {
    if ok == 0 {
        Err(std::io::Error::last_os_error().into())
    } else {
        Ok(())
    }
}

pub struct Notifications(OwnedHandle);
impl Notifications {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let port =
            owned(unsafe { CreateIoCompletionPort(INVALID_HANDLE_VALUE, null_mut(), 0, 1) })?;
        let reader = port.try_clone()?;
        let window = hwnd as usize;
        std::thread::Builder::new().spawn(move || unsafe {
            loop {
                let (mut msg, mut token, mut ptr) = (0, 0, null_mut());
                if GetQueuedCompletionStatus(
                    reader.as_raw_handle(),
                    &mut msg,
                    &mut token,
                    &mut ptr,
                    INFINITE,
                ) == 0
                    || token == 0
                {
                    break;
                }
                if msg == JOB_OBJECT_MSG_ACTIVE_PROCESS_ZERO {
                    PostMessageW(window as _, DONE, token, 0);
                }
            }
        })?;
        Ok(Self(port))
    }
}
impl Drop for Notifications {
    fn drop(&mut self) {
        unsafe {
            PostQueuedCompletionStatus(self.0.as_raw_handle(), 0, 0, null_mut());
        }
    }
}

pub struct Run {
    job: OwnedHandle,
    root: OwnedHandle,
    pub token: usize,
    pub start: Instant,
    batch: PathBuf,
}
impl Run {
    pub fn launch(base: &Path, p: &Project, notify: &Notifications) -> Result<Self> {
        p.validate()?;
        let cwd = p
            .cwd
            .as_deref()
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .or_else(|| std::env::var_os("USERPROFILE").map(PathBuf::from))
            .ok_or("请选择工作目录")?;
        if !cwd.is_absolute() || !cwd.is_dir() {
            return Err("工作目录不存在或不是绝对路径".into());
        }
        if !p.task() {
            if let Some(port) = p.port {
                if ports::listeners()?.iter().any(|x| x.port == port) {
                    return Err("端口已占用，请先到服务监控核对。".into());
                }
            }
        }
        fs::create_dir_all(base.join("cache"))?;
        fs::create_dir_all(base.join("logs"))?;
        let token = (store::random()? as usize) | 1;
        let batch = base.join(format!("cache/run-{token:016x}.cmd"));
        let mut script = fs::File::create_new(&batch)?;
        let result = (|| -> Result<_> {
            write!(
                script,
                "@echo off\r\nchcp 65001 >nul\r\n{}\r\nexit /b %errorlevel%\r\n",
                p.command.replace("\r\n", "\n").replace('\n', "\r\n")
            )?;
            drop(script);
            let path = p.log(base);
            if path.metadata().is_ok_and(|m| m.len() > 4 * 1024 * 1024) {
                fs::rename(&path, path.with_extension("log.1"))?;
            }
            let mut log = fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(path)?;
            write!(log, "\r\n--- {} ---\r\n", p.name)?;
            let input = fs::File::open("NUL")?;
            unsafe {
                let job = owned(CreateJobObjectW(null(), null()))?;
                let handle = job.as_raw_handle();
                let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
                limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
                check(SetInformationJobObject(
                    handle,
                    JobObjectExtendedLimitInformation,
                    &limits as *const _ as _,
                    size_of_val(&limits) as _,
                ))?;
                let association = JOBOBJECT_ASSOCIATE_COMPLETION_PORT {
                    CompletionKey: token as _,
                    CompletionPort: notify.0.as_raw_handle(),
                };
                check(SetInformationJobObject(
                    handle,
                    JobObjectAssociateCompletionPortInformation,
                    &association as *const _ as _,
                    size_of_val(&association) as _,
                ))?;
                let mut sys = [0; 512];
                let n = GetSystemDirectoryW(sys.as_mut_ptr(), 512) as usize;
                if n == 0 || n >= 512 {
                    return Err("无法定位 Windows 命令解释器".into());
                }
                let cmd = format!("{}\\cmd.exe", String::from_utf16_lossy(&sys[..n]));
                let script_path = batch.to_str().ok_or("脚本路径无效")?;
                if script_path.contains('%') {
                    return Err("安装路径不能包含百分号".into());
                }
                let mut line = w(&format!("cmd.exe /d /v:off /s /c \"\"{script_path}\"\""));
                let mut info = PROCESS_INFORMATION::default();
                let output = log.as_raw_handle();
                let stdin = input.as_raw_handle();
                check(SetHandleInformation(
                    output,
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                ))?;
                check(SetHandleInformation(
                    stdin,
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                ))?;
                let si = STARTUPINFOW {
                    cb: size_of::<STARTUPINFOW>() as _,
                    dwFlags: STARTF_USESTDHANDLES,
                    hStdInput: stdin,
                    hStdOutput: output,
                    hStdError: output,
                    ..Default::default()
                };
                check(CreateProcessW(
                    w(&cmd).as_ptr(),
                    line.as_mut_ptr(),
                    null(),
                    null(),
                    1,
                    CREATE_NO_WINDOW | CREATE_SUSPENDED,
                    null(),
                    w(&cwd.to_string_lossy()).as_ptr(),
                    &si,
                    &mut info,
                ))?;
                let root = owned(info.hProcess)?;
                let _thread = owned(info.hThread)?;
                // No project code may run outside our private job.
                if AssignProcessToJobObject(handle, info.hProcess) == 0
                    || ResumeThread(info.hThread) == u32::MAX
                {
                    let err = std::io::Error::last_os_error();
                    TerminateProcess(info.hProcess, 1);
                    return Err(err.into());
                }
                Ok(Self {
                    job,
                    root,
                    token,
                    start: Instant::now(),
                    batch: batch.clone(),
                })
            }
        })();
        if result.is_err() {
            let _ = fs::remove_file(batch);
        }
        result
    }
    pub fn owns(&self, pid: u32) -> bool {
        unsafe {
            let Ok(p) = owned(OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid)) else {
                return false;
            };
            let mut yes = 0;
            IsProcessInJob(p.as_raw_handle(), self.job.as_raw_handle(), &mut yes) != 0 && yes != 0
        }
    }
    pub fn result(&self) -> Result<Option<u32>> {
        unsafe {
            let mut info = JOBOBJECT_BASIC_ACCOUNTING_INFORMATION::default();
            check(QueryInformationJobObject(
                self.job.as_raw_handle(),
                JobObjectBasicAccountingInformation,
                &mut info as *mut _ as _,
                size_of_val(&info) as _,
                null_mut(),
            ))?;
            if info.ActiveProcesses > 0 {
                return Ok(None);
            }
            let mut code = 0;
            check(GetExitCodeProcess(self.root.as_raw_handle(), &mut code))?;
            Ok(Some(code))
        }
    }
    pub fn stop(&self, token: usize) -> Result<()> {
        if self.token != token {
            return Err("运行身份已变化".into());
        }
        unsafe {
            check(TerminateJobObject(self.job.as_raw_handle(), 130))?;
        }
        for _ in 0..100 {
            if self.result()?.is_some() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(15));
        }
        Err("正在停止，请稍后核对".into())
    }
}
impl Drop for Run {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.batch);
    }
}
