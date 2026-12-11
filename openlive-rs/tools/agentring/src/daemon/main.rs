use tokio::net::TcpListener;

#[tokio::main]
async fn main() {
    let listener = TcpListener::bind("0.0.0.0:3001")
        .await
        .expect("Failed to bind daemon socket");

    println!("Daemon server listening on http://{}", listener.local_addr().unwrap());

    axum::serve(listener, axum::Router::new()).await.unwrap();
}
