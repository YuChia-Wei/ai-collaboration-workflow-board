use std::{env, net::SocketAddr, path::PathBuf};

pub struct Config {
    pub address: SocketAddr,
    pub database: PathBuf,
    pub gateway_key: String,
    pub planner: bool,
}

impl Config {
    pub fn read() -> Result<Self, Box<dyn std::error::Error>> {
        let mut args = env::args().skip(1);
        let address: SocketAddr = match args.next().as_deref() {
            None => "127.0.0.1:5181".parse()?,
            Some("--urls") => args
                .next()
                .and_then(|url| url.strip_prefix("http://").and_then(|s| s.parse().ok()))
                .ok_or("expected --urls http://127.0.0.1:PORT")?,
            _ => return Err("expected --urls http://127.0.0.1:PORT".into()),
        };
        if args.next().is_some() || !address.ip().is_loopback() {
            return Err("only a loopback address is supported".into());
        }
        let gateway_key = env::var("Board__GatewayKey").map_err(|_| "missing Board__GatewayKey")?;
        if gateway_key.len() != 64 || !gateway_key.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("Board__GatewayKey requires 64 hex characters".into());
        }
        let planner = match env::var("Board__Access").as_deref() {
            Ok("Planner") | Err(env::VarError::NotPresent) => true,
            Ok("ReadOnly") => false,
            _ => return Err("Board__Access must be Planner or ReadOnly".into()),
        };
        let database = match env::var_os("Board__Database") {
            Some(path) => PathBuf::from(path),
            None => {
                let dir = env::current_dir()?.join("App_Data");
                std::fs::create_dir_all(&dir)?;
                dir.join("workflow-board-rust.sqlite")
            }
        };
        Ok(Self {
            address,
            database,
            gateway_key,
            planner,
        })
    }
}
