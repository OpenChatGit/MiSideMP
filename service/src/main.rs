#[tokio::main]
async fn main() -> std::io::Result<()> {
    let address = std::env::var("MISIDEMP_BIND").unwrap_or_else(|_| "127.0.0.1:8080".into());
    let listener = tokio::net::TcpListener::bind(&address).await?;
    println!("MiSideMP service listening on {}", listener.local_addr()?);
    misidemp_service::serve(listener, async { let _ = tokio::signal::ctrl_c().await; }).await
}
