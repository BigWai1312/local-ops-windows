use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    io::{Read, Seek, SeekFrom, Write},
};
use windows_sys::Win32::Security::Cryptography::*;

pub fn random() -> Result<u64> {
    let mut bytes = [0u8; 8];
    if unsafe {
        BCryptGenRandom(
            null_mut(),
            bytes.as_mut_ptr(),
            8,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } != 0
    {
        return Err("系统随机数不可用".into());
    }
    Ok(u64::from_le_bytes(bytes))
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Project {
    #[serde(default)]
    pub id: String,
    pub name: String,
    pub command: String,
    pub cwd: Option<String>,
    pub port: Option<u16>,
    #[serde(default)]
    pub notes: Option<String>,
    #[serde(default)]
    pub kind: Option<String>,
}
impl Project {
    pub fn validate(&self) -> Result<()> {
        if self.name.trim().is_empty()
            || self.command.trim().is_empty()
            || self.port == Some(0)
            || !matches!(self.kind.as_deref(), None | Some("service" | "task"))
            || [
                &self.name,
                &self.command,
                self.cwd.as_deref().unwrap_or(""),
                self.notes.as_deref().unwrap_or(""),
            ]
            .iter()
            .any(|s| s.contains('\0'))
        {
            return Err("请检查项目名称、命令、类型和端口。".into());
        }
        Ok(())
    }
    pub fn task(&self) -> bool {
        self.kind.as_deref() == Some("task")
    }
    pub fn log(&self, base: &Path) -> PathBuf {
        base.join("logs").join(format!("{}.log", self.id))
    }
}

#[derive(Serialize, Deserialize, Default)]
pub struct Config {
    pub apps: Vec<Project>,
    #[serde(rename = "schemaVersion", default)]
    version: u32,
}

pub fn read(path: &Path, import: bool) -> Result<Vec<Project>> {
    let f = fs::File::open(path)?;
    if f.metadata()?.len() > 8 * 1024 * 1024 {
        return Err("配置文件过大".into());
    }
    let mut cfg: Config = serde_json::from_reader(f)?;
    if cfg.version > 1 {
        return Err("不支持的配置版本".into());
    }
    let mut ids = HashSet::new();
    for p in &mut cfg.apps {
        p.validate()?;
        if import {
            p.id = format!("{:016x}", random()?);
        }
        if p.id.len() != 16
            || !p.id.bytes().all(|c| c.is_ascii_hexdigit())
            || !ids.insert(p.id.to_lowercase())
        {
            return Err("项目 ID 无效或重复".into());
        }
    }
    Ok(cfg.apps)
}

pub fn save(path: &Path, apps: Vec<Project>) -> Result<Vec<Project>> {
    fs::create_dir_all(path.parent().unwrap())?;
    let cfg = Config { apps, version: 1 };
    let temp = path.with_extension(format!("{:016x}.tmp", random()?));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| -> Result<()> {
        serde_json::to_writer_pretty(&mut file, &cfg)?;
        file.flush()?;
        file.sync_all()?;
        drop(file);
        if path.try_exists()? {
            read(path, false)?;
            let backup = path.with_extension("json.bak");
            let tmp = temp.with_extension("bak.tmp");
            fs::copy(path, &tmp)?;
            fs::rename(tmp, backup)?;
        }
        fs::rename(&temp, path)?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result?;
    Ok(cfg.apps)
}

pub fn tail(path: &Path) -> Result<String> {
    let mut f = fs::File::open(path)?;
    let offset = f.metadata()?.len().saturating_sub(65536);
    f.seek(SeekFrom::Start(offset))?;
    let mut bytes = vec![];
    f.take(65536).read_to_end(&mut bytes)?;
    Ok(match std::str::from_utf8(&bytes) {
        Ok(s) => s.to_owned(),
        Err(_) => unsafe {
            use windows_sys::Win32::Globalization::*;
            let mut buf = vec![0u16; bytes.len()];
            let n = MultiByteToWideChar(
                CP_OEMCP,
                0,
                bytes.as_ptr(),
                bytes.len() as _,
                buf.as_mut_ptr(),
                buf.len() as _,
            );
            String::from_utf16_lossy(&buf[..n as usize])
        },
    }
    .replace('\0', " ")
    .replace("\r\n", "\n")
    .replace('\n', "\r\n"))
}
