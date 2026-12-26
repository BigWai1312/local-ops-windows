use super::*;
use std::time::{Duration, Instant};
struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let p = std::env::current_dir()
            .unwrap()
            .join("../tmp")
            .join(format!("轻量 测试-{:x}", store::random().unwrap()));
        fs::create_dir_all(&p).unwrap();
        Self(p)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap()
    }
}
fn fixture(cmd: &str) -> Project {
    Project {
        id: "abc0012300000000".into(),
        name: "样例".into(),
        command: cmd.into(),
        ..Default::default()
    }
}
#[test]
fn config_import() {
    let d = Temp::new();
    let p = d.0.join("old.json");
    fs::write(&p,r#"{"apps":[{"id":"../","name":"demo","command":"echo 1","runToken":"discard","cwd":null,"kind":"service"}]}"#).unwrap();
    assert!(store::read(&p, false).is_err());
    let apps = store::read(&p, true).unwrap();
    let path = d.0.join("data/config.json");
    store::save(&path, apps).unwrap();
    assert!(!fs::read_to_string(&path).unwrap().contains("discard"));
    store::save(&path, vec![]).unwrap();
    assert_eq!(
        store::read(&path.with_extension("json.bak"), false)
            .unwrap()
            .len(),
        1
    );
    fs::write(&path, "broken").unwrap();
    assert!(store::save(&path, vec![]).is_err());
    assert_eq!(fs::read_to_string(path).unwrap(), "broken");
}
#[test]
fn ipv4_and_ipv6() {
    for addr in ["127.0.0.1:0", "[::1]:0"] {
        let socket = std::net::TcpListener::bind(addr).unwrap();
        let a = socket.local_addr().unwrap();
        let l = ports::listeners()
            .unwrap()
            .into_iter()
            .find(|s| s.port == a.port() && s.addr == a.ip() && s.pid == std::process::id())
            .unwrap();
        assert_eq!(l.url(), Some(format!("http://{a}/")));
        assert!(ports::force(null_mut(), l.port, l.pid, 0, false).is_err());
        assert!(jobs::Run::launch(
            &Temp::new().0,
            &Project {
                port: Some(l.port),
                ..fixture("exit /b 0")
            },
            &jobs::Notifications::new(null_mut()).unwrap()
        )
        .is_err());
    }
}
#[test]
fn real_job() {
    let d = Temp::new();
    let n = jobs::Notifications::new(null_mut()).unwrap();
    let p = fixture("echo 任务输出\r\nexit /b 7");
    let job = jobs::Run::launch(&d.0, &p, &n).unwrap();
    let start = Instant::now();
    while job.result().unwrap().is_none() {
        assert!(start.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(20))
    }
    assert_eq!(job.result().unwrap(), Some(7));
    assert!(store::tail(&p.log(&d.0)).unwrap().contains("任务输出"));
    let job = jobs::Run::launch(
        &d.0,
        &fixture(r#"start "" /b powershell.exe -NoProfile -Command "Start-Sleep -Seconds 15""#),
        &n,
    )
    .unwrap();
    std::thread::sleep(Duration::from_millis(500));
    assert!(job.stop(job.token ^ 1).is_err());
    assert!(job.result().unwrap().is_none());
    job.stop(job.token).unwrap();
    assert!(job.result().unwrap().is_some());
}
#[test]
fn read_only_import_check() -> Result<()> {
    if let Some(path) = std::env::var_os("LITE_CHECK_IMPORT") {
        let apps = store::read(Path::new(&path), true)?;
        println!(
            "Validated {} projects without executing commands",
            apps.len()
        );
    }
    Ok(())
}
#[test]
fn completion_while_hidden() -> Result<()> {
    let temp = Temp::new();
    unsafe {
        let h = CreateWindowExW(
            0,
            w("STATIC").as_ptr(),
            null(),
            0,
            0,
            0,
            0,
            0,
            HWND_MESSAGE,
            null_mut(),
            null_mut(),
            null(),
        );
        assert!(!h.is_null());
        let notify = jobs::Notifications::new(h)?;
        let run = jobs::Run::launch(&temp.0, &fixture("exit /b 7"), &notify)?;
        let before = Instant::now();
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, h, DONE, DONE, PM_REMOVE) == 0 {
            assert!(before.elapsed() < Duration::from_secs(5));
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(msg.wParam, run.token);
        assert_eq!(run.result()?, Some(7));
        DestroyWindow(h);
    }
    Ok(())
}
