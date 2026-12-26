use clap::Parser;
use std::path::PathBuf;
#[derive(Parser)]
#[command(
    version,
    about = "RustyTavern serves the CLI and browser on this computer."
)]
struct Options {
    #[arg(long)]
    home: Option<PathBuf>,
    #[arg(long, default_value_t = 0)]
    port: u16,
    #[arg(long)]
    web_dir: Option<PathBuf>,
    #[arg(long)]
    open: bool,
}
#[tokio::main(worker_threads = 2)]
async fn main() {
    let opts = Options::parse();
    let dist = opts.web_dir.unwrap_or_else(|| {
        let packaged = std::env::current_exe().unwrap().with_file_name("web");
        if packaged.join("index.html").is_file() {
            packaged
        } else {
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../web/dist")
        }
    });
    let home = opts
        .home
        .map(Ok)
        .unwrap_or_else(rustytavern::config::default_home);
    let result = match home {
        Ok(home) => rustytavern_server::serve(home, opts.port, dist, opts.open).await,
        Err(e) => Err(e),
    };
    if let Err(e) = result {
        eprintln!("{}", e.message);
        std::process::exit(e.exit_code())
    }
}
