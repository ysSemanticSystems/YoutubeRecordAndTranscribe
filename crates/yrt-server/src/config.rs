use std::net::SocketAddr;
use std::path::PathBuf;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub bind_addr: String,
    pub data_dir: PathBuf,
    pub db_path: PathBuf,
    pub qdrant_url: String,
    pub frontend_dist: PathBuf,
}

impl AppConfig {
    pub fn from_env() -> anyhow::Result<Self> {
        let data_dir = std::env::var("YRT_DATA_DIR")
            .map(PathBuf::from)
            .unwrap_or_else(|_| dirs::home_dir().unwrap_or_default().join(".yrt"));
        Ok(Self {
            bind_addr: std::env::var("YRT_BIND").unwrap_or_else(|_| "127.0.0.1:8787".into()),
            db_path: data_dir.join("yrt.db"),
            data_dir: data_dir.clone(),
            qdrant_url: std::env::var("YRT_QDRANT_URL")
                .unwrap_or_else(|_| "http://127.0.0.1:16333".into()),
            frontend_dist: std::env::var("YRT_FRONTEND_DIST")
                .map(PathBuf::from)
                .unwrap_or_else(|_| PathBuf::from("frontend/dist")),
        })
    }

    pub fn socket_addr(&self) -> anyhow::Result<SocketAddr> {
        Ok(self.bind_addr.parse()?)
    }
}
