use super::*;
use serde::Deserialize;
use std::{ffi::c_void, io::Write, sync::mpsc, time::Duration};
use windows_sys::Win32::{Networking::WinHttp::*, Security::Cryptography::*, System::Registry::*};

const OWNER_REPO: &str = "BigWai1312/local-ops-windows";
const SETUP: &str = "LocalOpsLite-Setup.exe";
const PORTABLE: &str = "LocalOpsLite-portable.zip";
const VERSION: &str = env!("CARGO_PKG_VERSION");
const LIMIT: usize = 32 * 1024 * 1024;
pub const FINISHED: u32 = WM_APP + 6;
pub const DAY: u32 = 86_400_000;

pub fn installed(base: &Path) -> bool {
    let mut buf = vec![0u16; 32768];
    let mut n = (buf.len() * 2) as u32;
    let key = w(r"Software\Microsoft\Windows\CurrentVersion\Uninstall\LocalOpsLite_is1");
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            w("InstallLocation").as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr() as _,
            &mut n,
        ) != 0
            || n < 4
        {
            return false;
        }
    }
    let path = String::from_utf16_lossy(&buf[..(n / 2 - 1) as usize]);
    matches!((base.canonicalize(),Path::new(&path).canonicalize()),(Ok(a),Ok(b)) if a==b)
}

struct Http(*mut c_void);
impl Http {
    fn new(h: *mut c_void) -> Result<Self> {
        jobs::check((!h.is_null()) as _)?;
        Ok(Self(h))
    }
}
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn cdn_path(url: &str) -> Result<&str> {
    let path = url
        .strip_prefix("https://release-assets.githubusercontent.com")
        .ok_or("非 GitHub 发布源")?;
    if !path.starts_with('/') || path.starts_with("//") || path.contains(['\\', '\r', '\n', '\0']) {
        return Err("下载地址无效".into());
    }
    Ok(path)
}
fn get(host: &str, path: &str, limit: usize) -> Result<Vec<u8>> {
    unsafe {
        let s = Http::new(WinHttpOpen(
            w("LocalOpsLite").as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            null(),
            null(),
            0,
        ))?;
        jobs::check(WinHttpSetTimeouts(s.0, 5000, 7000, 10000, 15000))?;
        let c = Http::new(WinHttpConnect(s.0, w(host).as_ptr(), 443, 0))?;
        let r = Http::new(WinHttpOpenRequest(
            c.0,
            w("GET").as_ptr(),
            w(path).as_ptr(),
            null(),
            null(),
            null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        let deny = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        jobs::check(WinHttpSetOption(
            r.0,
            WINHTTP_OPTION_REDIRECT_POLICY,
            &deny as *const _ as _,
            4,
        ))?;
        jobs::check(WinHttpSendRequest(r.0, null(), 0, null(), 0, 0, 0))?;
        jobs::check(WinHttpReceiveResponse(r.0, null_mut()))?;
        let mut status = 0u32;
        let mut n = 4;
        jobs::check(WinHttpQueryHeaders(
            r.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            null(),
            &mut status as *mut _ as _,
            &mut n,
            null_mut(),
        ))?;
        if host == "github.com" && matches!(status, 301 | 302 | 303 | 307 | 308) {
            let mut dest = vec![0u16; 8192];
            n = (dest.len() * 2) as _;
            jobs::check(WinHttpQueryHeaders(
                r.0,
                WINHTTP_QUERY_LOCATION,
                null(),
                dest.as_mut_ptr() as _,
                &mut n,
                null_mut(),
            ))?;
            let url = String::from_utf16(&dest[..(n / 2) as usize])?;
            return get(
                "release-assets.githubusercontent.com",
                cdn_path(url.trim_end_matches('\0'))?,
                limit,
            );
        }
        if status != 200 {
            return Err(format!("GitHub HTTP {status}").into());
        }
        let mut data = vec![];
        let mut buf = [0u8; 16384];
        loop {
            jobs::check(WinHttpReadData(
                r.0,
                buf.as_mut_ptr() as _,
                buf.len() as _,
                &mut n,
            ))?;
            if n == 0 {
                break;
            }
            if data.len() + n as usize > limit {
                return Err("GitHub 返回内容过大".into());
            }
            data.extend_from_slice(&buf[..n as usize]);
        }
        Ok(data)
    }
}
#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    size: usize,
    digest: Option<String>,
    state: String,
    browser_download_url: String,
}
#[derive(Debug, Clone)]
pub struct Version {
    pub tag: String,
    size: usize,
    hash: String,
}
impl Version {
    pub fn page(&self) -> String {
        format!("https://github.com/{OWNER_REPO}/releases/tag/{}", self.tag)
    }
}
fn semver(v: &str) -> Option<[u32; 3]> {
    let mut out = [0; 3];
    let mut parts = v.split('.');
    for n in &mut out {
        let p = parts.next()?;
        *n = p.parse().ok()?;
        if n.to_string() != p {
            return None;
        }
    }
    parts.next().is_none().then_some(out)
}
fn select(data: &[u8], setup: bool, current: [u32; 3]) -> Result<Option<Version>> {
    let releases: Vec<Release> = serde_json::from_slice(data)?;
    let pick = releases
        .into_iter()
        .filter(|r| !r.draft && !r.prerelease)
        .filter_map(|r| Some((semver(r.tag_name.strip_prefix("lite-v")?)?, r)))
        .max_by_key(|(v, _)| *v);
    let Some((v, r)) = pick else {
        return Err("尚无 Lite 正式发布".into());
    };
    let name = if setup { SETUP } else { PORTABLE };
    let url = format!(
        "https://github.com/{OWNER_REPO}/releases/download/{}/{name}",
        r.tag_name
    );
    let asset = r
        .assets
        .iter()
        .find(|a| {
            a.name == name
                && a.state == "uploaded"
                && a.browser_download_url == url
                && a.size > 0
                && a.size <= LIMIT
        })
        .ok_or("发行附件缺失或来源不符")?;
    let hash = asset
        .digest
        .as_deref()
        .and_then(|s| s.strip_prefix("sha256:"))
        .filter(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit()))
        .ok_or("缺少有效的 SHA-256 摘要")?;
    Ok((v > current).then(|| Version {
        tag: r.tag_name,
        size: asset.size,
        hash: hash.to_ascii_lowercase(),
    }))
}
fn check(setup: bool) -> Result<Option<Version>> {
    let data = get(
        "api.github.com",
        &format!("/repos/{OWNER_REPO}/releases?per_page=20"),
        2 * 1024 * 1024,
    )?;
    select(&data, setup, semver(VERSION).unwrap())
}
fn verify(data: &[u8], v: &Version) -> Result<()> {
    let mut hash = [0u8; 32];
    if data.len() != v.size
        || unsafe {
            BCryptHash(
                BCRYPT_SHA256_ALG_HANDLE,
                null(),
                0,
                data.as_ptr(),
                data.len() as _,
                hash.as_mut_ptr(),
                32,
            )
        } != 0
        || hash.iter().map(|x| format!("{x:02x}")).collect::<String>() != v.hash
    {
        return Err("安装包校验失败，已取消更新".into());
    }
    Ok(())
}
fn download(base: &Path, v: &Version) -> Result<PathBuf> {
    let data = get(
        "github.com",
        &format!("/{OWNER_REPO}/releases/download/{}/{SETUP}", v.tag),
        v.size,
    )?;
    verify(&data, v)?;
    let dir = base.join("cache/updates");
    fs::create_dir_all(&dir)?;
    let path = dir.join(format!("{}-{:016x}.exe", v.tag, store::random()?));
    let mut f = fs::File::create_new(&path)?;
    f.write_all(&data)?;
    f.sync_all()?;
    Ok(path)
}

pub enum Outcome {
    Checked(Option<Version>),
    Ready(PathBuf, Version),
}
pub struct Pending {
    pub manual: bool,
    pub downloading: bool,
    pub rx: mpsc::Receiver<std::result::Result<Outcome, String>>,
}
pub fn begin(
    h: HWND,
    base: PathBuf,
    setup: bool,
    manual: bool,
    version: Option<Version>,
) -> Result<Pending> {
    let (tx, rx) = mpsc::channel();
    let window = h as usize;
    let downloading = version.is_some();
    std::thread::Builder::new().spawn(move || {
        let result = match version {
            Some(v) => download(&base, &v).map(|p| Outcome::Ready(p, v)),
            None => check(setup).map(Outcome::Checked),
        };
        if tx.send(result.map_err(|e| e.to_string())).is_ok() {
            unsafe {
                PostMessageW(window as _, FINISHED, 0, 0);
            }
        }
    })?;
    Ok(Pending {
        manual,
        downloading,
        rx,
    })
}
pub fn launch(base: &Path, path: &Path, v: &Version) -> Result<()> {
    if !installed(base) {
        return Err("安装位置已变化".into());
    }
    let file = fs::OpenOptions::new().read(true).share_mode(1).open(path)?;
    use std::io::Read;
    use std::os::windows::fs::OpenOptionsExt;
    let mut data = Vec::new();
    (&file).take(LIMIT as u64 + 1).read_to_end(&mut data)?;
    verify(&data, v)?;
    std::process::Command::new(path)
        .arg(format!("/DIR={}", base.display()))
        .arg(if desktop::startup() {
            "/MERGETASKS=startup"
        } else {
            "/MERGETASKS=!startup"
        })
        .spawn()?;
    Ok(())
}
pub fn due(base: &Path) -> bool {
    base.join("cache/last-check")
        .metadata()
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.elapsed().ok())
        .is_none_or(|elapsed| elapsed >= Duration::from_millis(DAY as u64))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn select(data: &[u8], setup: bool) -> Result<Option<Version>> {
        super::select(data, setup, [0, 2, 0])
    }
    #[test]
    fn release_boundary() {
        let hash = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let data=serde_json::json!([{"tag_name":"v2.1.4","draft":false,"prerelease":false,"assets":[]},
            {"tag_name":"lite-v0.10.0","draft":false,"prerelease":false,"assets":[{"name":SETUP,"state":"uploaded","size":3,"digest":format!("sha256:{hash}"),"browser_download_url":format!("https://github.com/{OWNER_REPO}/releases/download/lite-v0.10.0/{SETUP}")}]}]).to_string();
        let v = select(data.as_bytes(), true).unwrap().unwrap();
        verify(b"abc", &v).unwrap();
        assert!(verify(b"xyz", &v).is_err());
        assert!(select(data.replace("0.10.0", "0.1.0").as_bytes(), true)
            .unwrap()
            .is_none());
        assert!(select(data.replace(OWNER_REPO, "elsewhere").as_bytes(), true).is_err());
        assert!(select(data.as_bytes(), false).is_err());
        assert!(select(data.replace("0.10.0", "1.0.0-rc1").as_bytes(), true).is_err());
        assert!(cdn_path("https://release-assets.githubusercontent.com.bad.invalid/x").is_err());
    }
    #[test]
    #[ignore = "requires a published release"]
    fn live_release() {
        let releases = get(
            "api.github.com",
            &format!("/repos/{OWNER_REPO}/releases?per_page=20"),
            2 * 1024 * 1024,
        )
        .unwrap();
        for (setup, name) in [(true, SETUP), (false, PORTABLE)] {
            let v = super::select(&releases, setup, [0, 0, 0]).unwrap().unwrap();
            let data = get(
                "github.com",
                &format!("/{OWNER_REPO}/releases/download/{}/{name}", v.tag),
                v.size,
            )
            .unwrap();
            verify(&data, &v).unwrap();
            assert!(
                super::select(&releases, setup, semver(&v.tag[6..]).unwrap())
                    .unwrap()
                    .is_none()
            );
        }
    }
}
