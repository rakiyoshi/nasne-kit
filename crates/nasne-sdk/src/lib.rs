//! Read-only nasne status and storage client. Requires a Tokio runtime.
//!
//! The provisional wire contract is documented in `docs/protocol/status-storage.md`.
//! Only synthetic mocks have been verified; hardware compatibility is unconfirmed.

mod models;

pub use models::{DeviceStatus, Hdd, StorageInfo, TuningStatus};

use std::{sync::Arc, time::Duration};

use reqwest::{Client, Url, redirect::Policy};
use serde::{Deserialize, de::DeserializeOwned};
use tokio::sync::Mutex;

/// Maximum status response body, including unknown fields (1 MiB).
pub const MAX_RESPONSE_BYTES: usize = 1024 * 1024;

/// Errors omit device addresses and response contents, including in debug output.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("invalid SDK configuration: {0}")]
    InvalidConfiguration(&'static str),
    #[error("device request timed out")]
    Timeout,
    #[error("device transport failed")]
    Transport,
    #[error("device returned HTTP {0}")]
    HttpStatus(u16),
    #[error("device returned error code {0}")]
    Device(i64),
    #[error("device response exceeds the size limit")]
    ResponseTooLarge,
    #[error("invalid device response: {0}")]
    InvalidResponse(&'static str),
}

/// A pooled HTTP client bound to one explicitly configured status origin.
/// Clones share the pool and a single in-flight request limit.
#[derive(Clone)]
pub struct NasneClient {
    http: Client,
    origin: Url,
    timeout: Duration,
    request_lock: Arc<Mutex<()>>,
}

impl NasneClient {
    /// Use an HTTP origin, e.g. `http://nasne.example:64210`.
    /// Include port 64210 for hardware. No request is sent during construction.
    pub fn new(origin: &str) -> Result<Self, Error> {
        Self::with_timeout(origin, Duration::from_secs(5))
    }

    /// The deadline includes waiting for another request and reading the body.
    pub fn with_timeout(origin: &str, timeout: Duration) -> Result<Self, Error> {
        if timeout.is_zero() || timeout > Duration::from_secs(60) {
            return Err(Error::InvalidConfiguration("timeout must be in (0, 60s]"));
        }
        let origin = Url::parse(origin)
            .map_err(|_| Error::InvalidConfiguration("expected an HTTP origin"))?;
        if origin.scheme() != "http"
            || origin.host_str().is_none()
            || !origin.username().is_empty()
            || origin.password().is_some()
            || origin.path() != "/"
            || origin.query().is_some()
            || origin.fragment().is_some()
            || origin.port() == Some(0)
        {
            return Err(Error::InvalidConfiguration(
                "expected an HTTP origin without credentials, path, query, or fragment",
            ));
        }
        let http = Client::builder()
            .no_proxy()
            .redirect(Policy::none())
            .retry(reqwest::retry::never())
            .timeout(timeout)
            .pool_max_idle_per_host(1)
            .build()
            .map_err(|_| Error::Transport)?;
        Ok(Self {
            http,
            origin,
            timeout,
            request_lock: Arc::new(Mutex::new(())),
        })
    }

    pub async fn get_device_name(&self) -> Result<String, Error> {
        #[derive(Deserialize)]
        struct Response {
            name: String,
        }
        let response: Response = self.get("boxNameGet", None).await?;
        Ok(response.name)
    }

    pub async fn get_device_status(&self) -> Result<DeviceStatus, Error> {
        self.get("boxStatusListGet", None).await
    }

    /// Returns listed disks without fetching per-disk capacity or assuming IDs.
    pub async fn list_hdds(&self) -> Result<Vec<Hdd>, Error> {
        #[derive(Deserialize)]
        struct Response {
            number: usize,
            #[serde(rename = "HDD")]
            hdds: Vec<Hdd>,
        }
        let response: Response = self.get("HDDListGet", None).await?;
        if response.number != response.hdds.len() {
            return Err(Error::InvalidResponse("HDD count does not match the list"));
        }
        let mut ids: Vec<_> = response.hdds.iter().map(|hdd| hdd.id).collect();
        ids.sort_unstable();
        if ids.windows(2).any(|pair| pair[0] == pair[1]) {
            return Err(Error::InvalidResponse("duplicate HDD IDs"));
        }
        Ok(response.hdds)
    }

    pub async fn get_storage_info(&self, id: u32) -> Result<StorageInfo, Error> {
        #[derive(Deserialize)]
        struct Response {
            #[serde(rename = "HDD")]
            hdd: StorageInfo,
        }
        let response: Response = self.get("HDDInfoGet", Some(id)).await?;
        if response.hdd.id != id {
            return Err(Error::InvalidResponse("HDD ID does not match the request"));
        }
        response.hdd.validate()?;
        Ok(response.hdd)
    }

    async fn get<T: DeserializeOwned>(&self, endpoint: &str, id: Option<u32>) -> Result<T, Error> {
        tokio::time::timeout(self.timeout, async {
            let _guard = self.request_lock.lock().await;
            let mut url = self.origin.clone();
            url.set_path(&format!("/status/{endpoint}"));
            if let Some(id) = id {
                url.query_pairs_mut().append_pair("id", &id.to_string());
            }
            let mut response = self.http.get(url).send().await.map_err(transport_error)?;
            if !response.status().is_success() {
                return Err(Error::HttpStatus(response.status().as_u16()));
            }
            if response
                .content_length()
                .is_some_and(|n| n > MAX_RESPONSE_BYTES as u64)
            {
                return Err(Error::ResponseTooLarge);
            }
            let mut body = Vec::new();
            while let Some(chunk) = response.chunk().await.map_err(transport_error)? {
                if chunk.len() > MAX_RESPONSE_BYTES - body.len() {
                    return Err(Error::ResponseTooLarge);
                }
                body.extend_from_slice(&chunk);
            }
            #[derive(Deserialize)]
            struct Header {
                errorcode: i64,
            }
            let header: Header = serde_json::from_slice(&body)
                .map_err(|_| Error::InvalidResponse("expected JSON with an integer errorcode"))?;
            if header.errorcode != 0 {
                return Err(Error::Device(header.errorcode));
            }
            serde_json::from_slice(&body)
                .map_err(|_| Error::InvalidResponse("payload does not match the status contract"))
        })
        .await
        .map_err(|_| Error::Timeout)?
    }
}

fn transport_error(error: reqwest::Error) -> Error {
    if error.is_timeout() {
        Error::Timeout
    } else {
        Error::Transport
    }
}
