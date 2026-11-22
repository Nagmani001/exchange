pub fn load_env() {
    let _ = dotenvy::dotenv();
}

pub fn init_tracing() {
    use tracing_subscriber::EnvFilter;
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info,sqlx=warn"));
    let _ = tracing_subscriber::fmt().with_env_filter(filter).try_init();
}

pub fn bootstrap() {
    load_env();
    init_tracing();
}

pub fn var(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|v| !v.is_empty())
}

pub fn var_or(name: &str, default: &str) -> String {
    var(name).unwrap_or_else(|| default.to_string())
}

pub fn require(name: &str) -> String {
    match var(name) {
        Some(v) => v,
        None => {
            eprintln!("missing required environment variable {name}");
            std::process::exit(1);
        }
    }
}
