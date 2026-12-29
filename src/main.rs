use serde::Deserialize;

mod http_server;

#[derive(Deserialize)]
struct Config {
    #[serde(default = "default_pet_server_port")]
    pet_server_port: u16,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            pet_server_port: default_pet_server_port(),
        }
    }
}

fn default_pet_server_port() -> u16 {
    3000
}

fn load_config(path: &str) -> Config {
    let contents = std::fs::read_to_string(path).expect("Failed to read config file");
    if path.ends_with(".toml") {
        toml::from_str(&contents).expect("Failed to parse TOML config")
    } else if path.ends_with(".json") {
        serde_json::from_str(&contents).expect("Failed to parse JSON config")
    } else {
        panic!("Config file must have .json or .toml extension");
    }
}

fn default_config_path() -> Option<String> {
    let home = dirs::home_dir()?;
    let dir = home.join(".rspets");
    let toml = dir.join("config.toml");
    if toml.is_file() {
        return Some(toml.to_string_lossy().into_owned());
    }
    let json = dir.join("config.json");
    if json.is_file() {
        return Some(json.to_string_lossy().into_owned());
    }
    None
}

#[tokio::main]
async fn main() {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new("info")),
        )
        .init();

    let mut config_path: Option<String> = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        if arg == "-c" {
            config_path = args.next();
        }
    }

    let config = if let Some(path) = config_path {
        load_config(&path)
    } else if let Some(path) = default_config_path() {
        load_config(&path)
    } else {
        Config::default()
    };

    http_server::run_http_server(config.pet_server_port).await;
}
