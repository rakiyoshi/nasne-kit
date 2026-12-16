//! Manual, read-only inspection. Never run by tests or CI.
use nasne_sdk::NasneClient;

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    if args.len() != 2 || args[0] != "--confirm-read-only" {
        return Err("usage: inspect --confirm-read-only http://HOST:64210".into());
    }
    let client = NasneClient::new(&args[1])?;
    println!("Device name: {:?}", client.get_device_name().await?);
    println!("Device status: {:?}", client.get_device_status().await?);
    for hdd in client.list_hdds().await? {
        println!("HDD: {hdd:?}");
        println!("Storage: {:?}", client.get_storage_info(hdd.id).await?);
    }
    Ok(())
}
