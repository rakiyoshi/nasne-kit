use connectrpc::Server;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    eprintln!("RPC connectivity proof of concept: http://127.0.0.1:8080");
    Server::bind("127.0.0.1:8080")
        .await?
        .serve_with_service(nasne_api::service())
        .await
}
