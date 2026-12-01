#[tokio::main]
async fn main() {
    std::process::exit(hyperresearch::cli::run().await);
}
