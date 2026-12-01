use reqwest::Client;
use std::sync::OnceLock;

static HTTP_CLIENT: OnceLock<Client> = OnceLock::new();

/// Returns a shared, long-lived reqwest::Client instance with connection pooling.
/// Using a single client reuses TCP connections and DNS cache across all Steam/Telegram/GitHub requests,
/// reducing latency and avoiding socket exhaustion.
pub fn get_client() -> &'static Client {
    HTTP_CLIENT.get_or_init(|| {
        Client::builder()
            .timeout(std::time::Duration::from_secs(15))
            .connect_timeout(std::time::Duration::from_secs(5))
            .pool_max_idle_per_host(10)
            .build()
            .unwrap_or_default()
    })
}
