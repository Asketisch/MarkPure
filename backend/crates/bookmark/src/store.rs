//! 深模块：持久化集合。
//!
//! 配置目录解析（`dirs.rs`）、原子写（`atomic.rs`）、损坏恢复、序列化、
//! 「加载→修改→保存」加锁、ID/时间戳生成全部藏在这一个 seam 之后。
//! 调用方只提供记录类型、集合键名，以及自己的字段与搜索谓词。

use crate::Error;
use mt_core::{atomic, dirs};
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

/// 存储后端 seam：生产用磁盘，测试注入内存。
pub(crate) trait Backend: Send + Sync {
    fn read(&self) -> Result<Option<Vec<u8>>, Error>;
    fn write(&self, bytes: &[u8]) -> Result<(), Error>;
    /// 损坏文件的隔离：改名备份，失败则移除。
    fn quarantine(&self) -> Result<(), Error>;
    fn path(&self) -> PathBuf;
}

/// 磁盘后端：配置目录来自 `core-lib::dirs`，原子写来自 `core-lib::atomic`。
struct DiskBackend {
    path: PathBuf,
}

impl Backend for DiskBackend {
    fn read(&self) -> Result<Option<Vec<u8>>, Error> {
        if !self.path.exists() {
            return Ok(None);
        }
        Ok(Some(std::fs::read(&self.path)?))
    }

    fn write(&self, bytes: &[u8]) -> Result<(), Error> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        atomic::atomic_write_bytes(&self.path, bytes)?;
        Ok(())
    }

    fn quarantine(&self) -> Result<(), Error> {
        let name = self.path.file_name().and_then(|s| s.to_str()).unwrap_or("store.json");
        let backup = self.path.with_file_name(format!("{name}.corrupt-{}", now_secs()));
        if std::fs::rename(&self.path, &backup).is_err() {
            let _ = std::fs::remove_file(&self.path);
        }
        Ok(())
    }

    fn path(&self) -> PathBuf {
        self.path.clone()
    }
}

/// 内存后端：让真实修改路径可在不碰用户配置目录的情况下测试。
#[cfg(test)]
struct MemoryBackend {
    bytes: Mutex<Option<Vec<u8>>>,
}

#[cfg(test)]
impl Backend for MemoryBackend {
    fn read(&self) -> Result<Option<Vec<u8>>, Error> {
        Ok(self.bytes.lock().unwrap_or_else(|p| p.into_inner()).clone())
    }

    fn write(&self, bytes: &[u8]) -> Result<(), Error> {
        *self.bytes.lock().unwrap_or_else(|p| p.into_inner()) = Some(bytes.to_vec());
        Ok(())
    }

    fn quarantine(&self) -> Result<(), Error> {
        *self.bytes.lock().unwrap_or_else(|p| p.into_inner()) = None;
        Ok(())
    }

    fn path(&self) -> PathBuf {
        PathBuf::from("memory://store")
    }
}

/// 深模块接口：一个泛型持久化集合。
pub(crate) struct PersistedStore<T> {
    backend: Box<dyn Backend>,
    key: &'static str,
    _marker: PhantomData<T>,
}

impl<T: Serialize + DeserializeOwned + Clone> PersistedStore<T> {
    /// 生产构造：应用配置目录下的文件（目录解析失败时回退当前目录）。
    pub(crate) fn disk(file_name: &'static str, key: &'static str) -> Self {
        let dir = dirs::app_config_dir().unwrap_or_else(|| PathBuf::from("."));
        std::fs::create_dir_all(&dir).ok();
        Self::with_backend(DiskBackend { path: dir.join(file_name) }, key)
    }

    /// 显式路径构造：供按路径加载/保存的兼容入口使用。
    pub(crate) fn at(path: &Path, key: &'static str) -> Self {
        Self::with_backend(DiskBackend { path: path.to_path_buf() }, key)
    }

    /// 内存构造：注入到真实修改路径中做测试。
    #[cfg(test)]
    pub(crate) fn memory(key: &'static str) -> Self {
        Self::with_backend(MemoryBackend { bytes: Mutex::new(None) }, key)
    }

    fn with_backend(backend: impl Backend + 'static, key: &'static str) -> Self {
        Self {
            backend: Box::new(backend),
            key,
            _marker: PhantomData,
        }
    }

    pub(crate) fn path(&self) -> PathBuf {
        self.backend.path()
    }

    /// 加载：不存在或反序列化失败（损坏）都返回空集合，损坏文件先隔离。
    pub(crate) fn load(&self) -> Result<Vec<T>, Error> {
        let Some(bytes) = self.backend.read()? else {
            return Ok(Vec::new());
        };
        match self.decode(&bytes) {
            Ok(items) => Ok(items),
            Err(e) => {
                eprintln!("[persisted-store] store corrupted, backing up and starting fresh: {e}");
                self.backend.quarantine()?;
                Ok(Vec::new())
            }
        }
    }

    /// 保存：序列化为 `{ key: [..] }` 后原子写入。
    pub(crate) fn save(&self, items: &[T]) -> Result<(), Error> {
        let bytes = self.encode(items)?;
        self.backend.write(&bytes)
    }

    /// 原子修改：持有全局锁完成「加载 → 变更 → 保存」，
    /// 并发的慢速 IPC 修改不会互相覆盖。所有的 add/update/remove
    /// 都走这里，因此用内存后端即可测试真实修改路径。
    pub(crate) fn mutate<R>(&self, change: impl FnOnce(&mut Vec<T>) -> Result<R, Error>) -> Result<R, Error> {
        let _guard = lock();
        let mut items = self.load()?;
        let result = change(&mut items)?;
        self.save(&items)?;
        Ok(result)
    }

    fn encode(&self, items: &[T]) -> Result<Vec<u8>, Error> {
        let mut map = BTreeMap::new();
        map.insert(self.key.to_string(), items.to_vec());
        Ok(serde_json::to_vec_pretty(&map)?)
    }

    fn decode(&self, bytes: &[u8]) -> Result<Vec<T>, Error> {
        let map: BTreeMap<String, Vec<T>> = serde_json::from_slice(bytes)?;
        Ok(map.get(self.key).cloned().unwrap_or_default())
    }
}

/// 当前 Unix 秒。系统时钟回拨到 1970 之前时返回 0 而不是 panic。
pub(crate) fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// 生成新 ID。混入进程内单调计数器，紧密连续调用也互不重复。
pub(crate) fn generate_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let seq = COUNTER.fetch_add(1, Ordering::Relaxed);

    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let rand_suffix = (now as u64).wrapping_mul(2654435761).rotate_left(17) ^ seq;
    format!("{:x}{:08x}", now, rand_suffix & 0xFFFFFFFF)
}

/// 「加载 → 修改 → 保存」序列的进程内锁。
static STORE_LOCK: Mutex<()> = Mutex::new(());

fn lock() -> MutexGuard<'static, ()> {
    // 持锁线程 panic 导致的毒化不应让功能整体不可用：取回内值继续。
    STORE_LOCK.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
