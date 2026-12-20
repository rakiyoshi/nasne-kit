//! Manual, read-only guide timing. Never run against hardware by tests or CI.
use std::time::{Duration, Instant};

use nasne_sdk::NasneClient;

const USAGE: &str = "usage: inspect-guide --confirm-read-only http://HOST:64210";

fn client(args: &[String]) -> Result<NasneClient, Box<dyn std::error::Error>> {
    let [confirmation, origin] = args else {
        return Err(USAGE.into());
    };
    if confirmation != "--confirm-read-only" {
        return Err(USAGE.into());
    }
    Ok(NasneClient::with_timeout(origin, Duration::from_secs(30))?)
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let client = client(&args)?;
    println!("Read-only terrestrial guide diagnostic; each HTTP request allows 30 seconds.");

    let started = Instant::now();
    let channels = client.list_channels(2).await;
    println!("Channel list elapsed: {} ms", started.elapsed().as_millis());
    let channels = channels?;
    println!("Channels: {}", channels.len());

    let started = Instant::now();
    let programs = client.get_program_guide(&channels).await;
    println!("Guide elapsed: {} ms", started.elapsed().as_millis());
    println!("Programs: {}", programs?.len());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requires_confirmation_and_a_valid_origin_before_any_read() {
        for args in [
            vec![],
            vec!["http://127.0.0.1:64210"],
            vec!["--wrong", "http://127.0.0.1:64210"],
            vec!["--confirm-read-only", "http://user:secret@127.0.0.1:64210"],
            vec!["--confirm-read-only", "http://127.0.0.1:64210", "extra"],
        ] {
            let args = args.into_iter().map(String::from).collect::<Vec<_>>();
            let error = client(&args).err().expect("invalid arguments must fail");
            assert!(!error.to_string().contains("secret"));
        }
        assert!(
            client(&[
                "--confirm-read-only".into(),
                "http://127.0.0.1:64210".into(),
            ])
            .is_ok()
        );
    }
}
