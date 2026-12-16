use serde::Deserialize;

use crate::Error;

/// Numeric device states are preserved without assigning unverified meanings.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceStatus {
    /// Missing tuning information remains unknown, rather than implying idle.
    pub tuning_status: Option<TuningStatus>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TuningStatus {
    pub status: i64,
    pub network_id: Option<u32>,
    pub transport_stream_id: Option<u32>,
    pub service_id: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hdd {
    pub id: u32,
    pub internal_flag: Option<i64>,
    pub mount_status: Option<i64>,
    pub register_flag: Option<i64>,
}

/// Capacity values are provisionally interpreted as bytes; confirm on hardware.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageInfo {
    pub id: u32,
    pub name: Option<String>,
    #[serde(rename = "totalVolumeSize")]
    pub total_bytes: Option<u64>,
    #[serde(rename = "usedVolumeSize")]
    pub used_bytes: Option<u64>,
    #[serde(rename = "freeVolumeSize")]
    pub free_bytes: Option<u64>,
}

impl StorageInfo {
    pub(crate) fn validate(&self) -> Result<(), Error> {
        if let Some(total) = self.total_bytes
            && (self.used_bytes.is_some_and(|used| used > total)
                || self.free_bytes.is_some_and(|free| free > total))
        {
            return Err(Error::InvalidResponse("HDD capacity exceeds total bytes"));
        }
        // Used and free may be sampled at different times; do not require equality.
        Ok(())
    }
}
