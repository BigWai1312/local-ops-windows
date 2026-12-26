use super::*;
use jobs::{check, owned};
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr},
    os::windows::io::{AsRawHandle, OwnedHandle},
};
use windows_sys::Win32::{
    NetworkManagement::IpHelper::*,
    Security::*,
    System::{
        ProcessStatus::*, RemoteDesktop::ProcessIdToSessionId,
        SystemInformation::GetWindowsDirectoryW, Threading::*, Time::*,
    },
};

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Listener {
    pub port: u16,
    pub pid: u32,
    pub addr: IpAddr,
}
impl Listener {
    pub fn url(&self) -> Option<String> {
        if !self.addr.is_loopback() && !self.addr.is_unspecified() {
            return None;
        }
        let ip = match self.addr {
            IpAddr::V4(a) if a.is_unspecified() => IpAddr::V4(Ipv4Addr::LOCALHOST),
            IpAddr::V6(a) if a.is_unspecified() => IpAddr::V6(Ipv6Addr::LOCALHOST),
            a => a,
        };
        Some(format!(
            "http://{}/",
            std::net::SocketAddr::new(ip, self.port)
        ))
    }
}
pub fn listeners() -> Result<Vec<Listener>> {
    let mut out = vec![];
    for family in [2, 23] {
        let mut buf = vec![0u32; 2048];
        for retry in 0..4 {
            let mut size = (buf.len() * 4) as u32;
            let status = unsafe {
                GetExtendedTcpTable(
                    buf.as_mut_ptr() as _,
                    &mut size,
                    0,
                    family,
                    TCP_TABLE_OWNER_PID_LISTENER,
                    0,
                )
            };
            if status == ERROR_INSUFFICIENT_BUFFER && retry < 3 {
                buf.resize((size as usize).div_ceil(4) + 128, 0);
                continue;
            }
            if status != 0 {
                return Err(std::io::Error::from_raw_os_error(status as _).into());
            }
            let width = if family == 2 { 6 } else { 14 };
            let n = buf[0] as usize;
            if n > (buf.len() - 1) / width {
                return Err("监听快照无效".into());
            }
            for row in buf[1..].chunks_exact(width).take(n) {
                let (addr, port) = if family == 2 {
                    (IpAddr::V4(row[1].to_ne_bytes().into()), row[2])
                } else {
                    let mut b = [0; 16];
                    for i in 0..4 {
                        b[4 * i..4 * i + 4].copy_from_slice(&row[i].to_ne_bytes());
                    }
                    (IpAddr::V6(b.into()), row[5])
                };
                out.push(Listener {
                    port: u16::from_be(port as u16),
                    pid: row[width - 1],
                    addr,
                });
            }
            break;
        }
    }
    out.sort();
    Ok(out)
}

pub struct Stats {
    pub path: String,
    pub created: u64,
    pub cpu: u64,
    pub memory: Option<usize>,
}
fn ticks(t: FILETIME) -> u64 {
    ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64
}
fn stats(h: HANDLE) -> Result<Stats> {
    unsafe {
        let mut path = vec![0; 32768];
        let mut len = path.len() as u32;
        check(QueryFullProcessImageNameW(
            h,
            0,
            path.as_mut_ptr(),
            &mut len,
        ))?;
        let [mut born, mut end, mut kernel, mut user] = [FILETIME::default(); 4];
        check(GetProcessTimes(
            h,
            &mut born,
            &mut end,
            &mut kernel,
            &mut user,
        ))?;
        let mut mem = PROCESS_MEMORY_COUNTERS::default();
        let memory = (GetProcessMemoryInfo(h, &mut mem, size_of_val(&mem) as _) != 0)
            .then_some(mem.WorkingSetSize);
        Ok(Stats {
            path: String::from_utf16(&path[..len as usize])?,
            created: ticks(born),
            cpu: ticks(kernel) + ticks(user),
            memory,
        })
    }
}
pub fn sample(pid: u32) -> Result<Stats> {
    let h = owned(unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) })?;
    stats(h.as_raw_handle())
}
fn token_user(handle: HANDLE) -> Result<Vec<usize>> {
    unsafe {
        let mut token = null_mut();
        check(OpenProcessToken(handle, TOKEN_QUERY, &mut token))?;
        let token = owned(token)?;
        let mut buf = vec![0usize; 128];
        let mut n = 0;
        check(GetTokenInformation(
            token.as_raw_handle(),
            TokenUser,
            buf.as_mut_ptr() as _,
            (buf.len() * size_of::<usize>()) as _,
            &mut n,
        ))?;
        Ok(buf)
    }
}
fn unique(port: u16, pid: u32) -> Result<()> {
    let ids = listeners()?
        .into_iter()
        .filter(|l| l.port == port)
        .map(|l| l.pid)
        .collect::<std::collections::HashSet<_>>();
    if ids.len() != 1 || !ids.contains(&pid) {
        return Err("端口监听者已变化或不唯一，操作取消。".into());
    }
    Ok(())
}
fn inspect(port: u16, pid: u32, created: u64, access: u32) -> Result<(OwnedHandle, String)> {
    if pid <= 4
        || pid == std::process::id()
        || port == 0
        || (9600..=9609).contains(&port)
        || created == 0
    {
        return Err("禁止操作此目标".into());
    }
    unsafe {
        let handle = owned(OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | 0x100000 | access,
            0,
            pid,
        ))?;
        let h = handle.as_raw_handle();
        let mut critical = 0;
        check(IsProcessCritical(h, &mut critical))?;
        let (mut a, mut b) = (0, 0);
        check(ProcessIdToSessionId(pid, &mut a))?;
        check(ProcessIdToSessionId(std::process::id(), &mut b))?;
        let user = token_user(h)?;
        let me = token_user(GetCurrentProcess())?;
        if critical != 0
            || a == 0
            || a != b
            || EqualSid(
                (*(user.as_ptr() as *const TOKEN_USER)).User.Sid,
                (*(me.as_ptr() as *const TOKEN_USER)).User.Sid,
            ) == 0
        {
            return Err("禁止操作系统服务、关键进程和其他用户的进程".into());
        }
        let s = stats(h)?;
        let mut win = vec![0; 32768];
        let n = GetWindowsDirectoryW(win.as_mut_ptr(), win.len() as _) as usize;
        if n == 0 || n >= win.len() {
            return Err("无法核实系统目录".into());
        }
        let path = fs::canonicalize(&s.path)?;
        let windows = fs::canonicalize(String::from_utf16(&win[..n])?)?;
        let name = path
            .file_name()
            .ok_or("路径无效")?
            .to_string_lossy()
            .to_lowercase();
        if s.created != created
            || path
                .to_string_lossy()
                .to_lowercase()
                .starts_with(&*windows.to_string_lossy().to_lowercase())
            || name.starts_with("localopswindows")
            || name.starts_with("local-ops-lite")
            || WaitForSingleObject(h, 0) != WAIT_TIMEOUT
        {
            return Err("目标已变化或属于受保护组件".into());
        }
        unique(port, pid)?;
        Ok((handle, s.path))
    }
}
pub fn force(hwnd: HWND, port: u16, pid: u32, created: u64, helper: bool) -> Result<()> {
    let (_p, path) = inspect(port, pid, created, 0)?;
    let mut t = SYSTEMTIME::default();
    let time = FILETIME {
        dwLowDateTime: created as u32,
        dwHighDateTime: (created >> 32) as u32,
    };
    unsafe {
        check(FileTimeToSystemTime(&time, &mut t))?;
    }
    let prompt=format!("端口 {port}    PID {pid}\n{path}\n启动于 {:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC\n\n强停会中断该进程的全部工作，未保存内容可能丢失。只结束此进程，确定继续？",t.wYear,t.wMonth,t.wDay,t.wHour,t.wMinute,t.wSecond);
    if !confirm(hwnd, &prompt) {
        return Ok(());
    }
    let (handle, current) = match inspect(port, pid, created, PROCESS_TERMINATE) {
        Err(e)
            if !helper
                && e.downcast_ref::<std::io::Error>()
                    .and_then(|e| e.raw_os_error())
                    == Some(5) =>
        {
            if confirm(hwnd, "访问被拒绝。是否打开一次性管理员确认窗口？") {
                shell(
                    hwnd,
                    "runas",
                    &std::env::current_exe()?.to_string_lossy(),
                    &format!("--resolve {port} {pid} {created}"),
                )?;
            }
            return Ok(());
        }
        result => result?,
    };
    if current != path {
        return Err("目标路径已变化".into());
    }
    unsafe {
        check(TerminateProcess(handle.as_raw_handle(), 1))?;
        if WaitForSingleObject(handle.as_raw_handle(), 3000) != WAIT_OBJECT_0 {
            return Err("已发出停止请求，尚未确认退出".into());
        }
    }
    Ok(())
}
