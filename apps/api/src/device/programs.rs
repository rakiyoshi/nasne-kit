use super::search::{Search, overlaps};
use super::*;
use nasne_sdk::Recurrence;
use std::{sync::Arc, time::Duration};
use tokio::{sync::Mutex, time::Instant};

const GUIDE_CACHE_TTL: Duration = Duration::from_secs(24 * 60 * 60);
/// Searches read up to three bands per page, so they revalidate less eagerly
/// than guide browsing.
const SEARCH_REVALIDATE_AFTER: Duration = Duration::from_secs(10 * 60);

#[derive(Default)]
pub(crate) struct GuideCache {
    /// Held during a fetch. A device answers one request at a time, so a second
    /// band fetched concurrently could time out while queued behind the first.
    fetch: Arc<Mutex<()>>,
    entries: [Arc<GuideSlot>; 3],
}

#[derive(Default)]
struct GuideSlot {
    entry: Mutex<Option<Arc<CachedGuide>>>,
    refresh: Arc<Mutex<()>>,
}

struct CachedGuide {
    fetched_at: Instant,
    channels: Vec<nasne_sdk::Channel>,
    programs: Vec<nasne_sdk::Program>,
}

impl GuideSlot {
    async fn cached(&self) -> Option<Arc<CachedGuide>> {
        self.entry
            .lock()
            .await
            .as_ref()
            .filter(|guide| guide.fetched_at.elapsed() < GUIDE_CACHE_TTL)
            .cloned()
    }
}

impl GuideCache {
    /// Returns the snapshot of one band. A cached snapshot that is at least
    /// `revalidate_after` old is also refreshed in the background.
    async fn get(
        &self,
        client: &NasneClient,
        band: u32,
        revalidate_after: Duration,
    ) -> Result<Arc<CachedGuide>, ConnectError> {
        let slot = self.entries[(band - 2) as usize].clone();
        if let Some(guide) = slot.cached().await {
            if guide.fetched_at.elapsed() >= revalidate_after
                && let Ok(refresh) = slot.refresh.clone().try_lock_owned()
            {
                let client = client.clone();
                let fetch = self.fetch.clone();
                tokio::spawn(async move {
                    let _refresh = refresh;
                    let _fetch = fetch.lock().await;
                    if let Ok(guide) = fetch_guide(&client, band).await {
                        *slot.entry.lock().await = Some(Arc::new(guide));
                    }
                });
            }
            return Ok(guide);
        }

        let _refresh = slot.refresh.lock().await;
        if let Some(guide) = slot.cached().await {
            return Ok(guide);
        }
        let _fetch = self.fetch.lock().await;
        let guide = Arc::new(fetch_guide(client, band).await?);
        *slot.entry.lock().await = Some(guide.clone());
        Ok(guide)
    }

    /// Reads several bands for a search. Missing bands come first, so they do not
    /// wait for the background refresh of a cached one.
    async fn get_all(
        &self,
        client: &NasneClient,
        bands: &[u32],
    ) -> Vec<(u32, Result<Arc<CachedGuide>, ConnectError>)> {
        let (mut missing, mut cached) = (Vec::new(), Vec::new());
        for &band in bands {
            let slot = &self.entries[(band - 2) as usize];
            if slot.cached().await.is_some() {
                cached.push(band);
            } else {
                missing.push(band);
            }
        }
        let mut guides = Vec::new();
        for band in missing.into_iter().chain(cached) {
            let guide = self.get(client, band, SEARCH_REVALIDATE_AFTER).await;
            guides.push((band, guide));
        }
        guides
    }
}

async fn fetch_guide(client: &NasneClient, band: u32) -> Result<CachedGuide, ConnectError> {
    let channels = client.list_channels(band).await.map_err(sdk_error)?;
    let mut programs = client
        .get_program_guide(&channels)
        .await
        .map_err(sdk_error)?;
    programs.sort_by_key(|p| (p.start_time.unwrap_or(i64::MAX), p.service_id, p.id.clone()));
    Ok(CachedGuide {
        fetched_at: Instant::now(),
        channels,
        programs,
    })
}

fn page_size(offset: u32, size: u32) -> Result<u32, ConnectError> {
    if offset > 1_000_000 || size > 64 {
        return Err(ConnectError::invalid_argument("invalid page bounds"));
    }
    Ok(if size == 0 { 32 } else { size })
}

fn broadcast(value: u32) -> Result<(), ConnectError> {
    if !(2..=4).contains(&value) {
        return Err(ConnectError::invalid_argument(
            "broadcasting_type must be 2, 3 or 4",
        ));
    }
    Ok(())
}

fn channel(value: nasne_sdk::Channel) -> Channel {
    Channel {
        broadcasting_type: value.broadcasting_type,
        network_id: u32::from(value.network_id),
        transport_stream_id: u32::from(value.transport_stream_id),
        service_id: u32::from(value.service_id),
        name: value.name,
        channel_number: value.channel_number,
        ..Default::default()
    }
}

fn program(value: nasne_sdk::Program) -> Program {
    Program {
        id: value.id,
        title: value.title,
        description: value.description,
        start_time: value.start_time,
        duration_seconds: value.duration_seconds,
        channel_name: value.channel_name,
        channel_number: value.channel_number,
        broadcasting_type: value.broadcasting_type,
        network_id: value.network_id,
        transport_stream_id: value.transport_stream_id,
        service_id: value.service_id,
        event_id: value.event_id,
        storage_id: value.storage_id,
        genres: value.genres,
        conflict_id: value.conflict_id,
        ..Default::default()
    }
}

/// Adds recurrence rules by reservation ID. Best effort: the list stays usable
/// without them, and an unspecified rule reads as unknown.
async fn add_recurrence(client: &NasneClient, reservations: &mut [Program]) {
    let snapshot = match client.reservation_snapshot().await {
        Ok(snapshot) => snapshot,
        Err(error) => {
            eprintln!("reservation_recurrence outcome=unavailable error={error}");
            return;
        }
    };
    for reservation in reservations {
        if let Some(entry) = snapshot.iter().find(|entry| entry.id == reservation.id) {
            reservation.recurrence = recurrence(&entry.condition_id).into();
        }
    }
}

fn recurrence(condition_id: &str) -> ReservationRecurrence {
    match Recurrence::from_condition_id(condition_id) {
        Some(Recurrence::Once) => ReservationRecurrence::Once,
        Some(Recurrence::Daily) => ReservationRecurrence::Daily,
        Some(Recurrence::MondayToFriday) => ReservationRecurrence::MondayToFriday,
        Some(Recurrence::MondayToSaturday) => ReservationRecurrence::MondayToSaturday,
        Some(Recurrence::Weekly) => ReservationRecurrence::Weekly,
        None => ReservationRecurrence::Other,
    }
}

#[allow(refining_impl_trait)]
impl ProgramService for DeviceApi {
    async fn list_channels(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, ListChannelsRequest>,
    ) -> ServiceResult<ListChannelsResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        broadcast(request.broadcasting_type)?;
        let channels = device
            .client
            .list_channels(request.broadcasting_type)
            .await
            .map_err(sdk_error)?;
        Response::ok(ListChannelsResponse {
            channels: channels.into_iter().map(channel).collect(),
            ..Default::default()
        })
    }

    async fn list_recordings(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, ListRecordingsRequest>,
    ) -> ServiceResult<ListRecordingsResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let size = page_size(request.offset, request.page_size)?;
        let result = device
            .client
            .list_recordings(request.offset, size)
            .await
            .map_err(sdk_error)?;
        Response::ok(ListRecordingsResponse {
            recordings: result.items.into_iter().map(program).collect(),
            total_count: result.total,
            next_offset: result.next_offset,
            ..Default::default()
        })
    }

    async fn list_reservations(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, ListReservationsRequest>,
    ) -> ServiceResult<ListReservationsResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let size = page_size(request.offset, request.page_size)?;
        let result = device
            .client
            .list_reservations(request.offset, size)
            .await
            .map_err(sdk_error)?;
        let mut reservations: Vec<_> = result.items.into_iter().map(program).collect();
        if request.include_recurrence && !reservations.is_empty() {
            add_recurrence(&device.client, &mut reservations).await;
        }
        Response::ok(ListReservationsResponse {
            reservations,
            total_count: result.total,
            next_offset: result.next_offset,
            ..Default::default()
        })
    }

    async fn get_program_guide(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, GetProgramGuideRequest>,
    ) -> ServiceResult<GetProgramGuideResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        broadcast(request.broadcasting_type)?;
        let (Some(start), Some(end)) = (request.start_time, request.end_time) else {
            return Err(ConnectError::invalid_argument(
                "start_time and end_time are required",
            ));
        };
        if start < 0 || end > 253402300799 || end <= start || end - start > 86400 {
            return Err(ConnectError::invalid_argument(
                "guide interval must be at most 24 hours",
            ));
        }
        let guide = device
            .guide_cache
            .get(&device.client, request.broadcasting_type, Duration::ZERO)
            .await?;
        let mut programs: Vec<_> = guide
            .programs
            .iter()
            .filter(|p| overlaps(p, start, end))
            .take(257)
            .cloned()
            .collect();
        let truncated = programs.len() > 256;
        programs.truncate(256);
        Response::ok(GetProgramGuideResponse {
            channels: guide.channels.iter().cloned().map(channel).collect(),
            programs: programs.into_iter().map(program).collect(),
            truncated,
            ..Default::default()
        })
    }

    async fn search_programs(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, SearchProgramsRequest>,
    ) -> ServiceResult<SearchProgramsResponse> {
        let (device, _permit) = self.resolve(request.device_id)?;
        let size = page_size(request.offset, request.page_size)?;
        let mut bands: Vec<u32> = request.broadcasting_types.iter().copied().collect();
        for band in &bands {
            broadcast(*band)?;
        }
        if bands.is_empty() {
            bands = vec![2, 3, 4];
        }
        bands.sort_unstable();
        bands.dedup();
        let search = Search::new(
            request.query,
            request.service_id,
            request.start_time,
            request.end_time,
        )
        .map_err(ConnectError::invalid_argument)?;

        let (mut guides, mut unavailable, mut failure) = (Vec::new(), Vec::new(), None);
        for (band, guide) in device.guide_cache.get_all(&device.client, &bands).await {
            match guide {
                Ok(guide) => guides.push(guide),
                Err(error) => {
                    unavailable.push(band);
                    failure.get_or_insert(error);
                }
            }
        }
        if let Some(error) = failure
            && guides.is_empty()
        {
            return Err(error);
        }
        unavailable.sort_unstable();

        // Normalizing a whole guide can take a while; keep it off the RPC threads.
        let (offset, size) = (request.offset as usize, size as usize);
        let (programs, total) =
            tokio::task::spawn_blocking(move || search_page(&guides, &search, offset, size))
                .await
                .map_err(|_| ConnectError::internal("program search failed"))?;
        let end = offset + programs.len();
        Response::ok(SearchProgramsResponse {
            next_offset: (!programs.is_empty() && end < total).then_some(end as u32),
            programs,
            total_count: total as u32,
            unavailable_broadcasting_types: unavailable,
            ..Default::default()
        })
    }
}

/// One page of matches in a stable order, and the number of all matches.
fn search_page(
    guides: &[Arc<CachedGuide>],
    search: &Search,
    offset: usize,
    size: usize,
) -> (Vec<Program>, usize) {
    let mut found: Vec<_> = guides
        .iter()
        .flat_map(|guide| &guide.programs)
        .filter(|p| search.matches(p))
        .collect();
    found.sort_by_key(|p| {
        (
            p.start_time.unwrap_or(i64::MAX),
            p.broadcasting_type,
            p.service_id,
            &p.id,
        )
    });
    let page = found.iter().skip(offset).take(size);
    (page.map(|&p| program(p.clone())).collect(), found.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };

    #[tokio::test]
    async fn a_day_old_entry_requires_a_successful_refresh_and_failures_are_not_cached() {
        let cache = GuideCache::default();
        let slot = &cache.entries[0];
        *slot.entry.lock().await = Some(Arc::new(CachedGuide {
            fetched_at: Instant::now() - (GUIDE_CACHE_TTL - Duration::from_secs(1)),
            channels: Vec::new(),
            programs: Vec::new(),
        }));
        assert!(slot.cached().await.is_some());
        *slot.entry.lock().await = Some(Arc::new(CachedGuide {
            fetched_at: Instant::now() - GUIDE_CACHE_TTL,
            channels: Vec::new(),
            programs: Vec::new(),
        }));
        assert!(slot.cached().await.is_none());

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let client =
            NasneClient::new(&format!("http://{}", listener.local_addr().unwrap())).unwrap();
        let task = tokio::spawn(async move {
            for status in [503, 200] {
                let (mut stream, _) = listener.accept().await.unwrap();
                let mut headers = Vec::new();
                while !headers.ends_with(b"\r\n\r\n") {
                    headers.push(stream.read_u8().await.unwrap());
                }
                let body = r#"{"errorcode":0,"channel":[]}"#;
                stream.write_all(format!(
                    "HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()
                ).as_bytes()).await.unwrap();
            }
        });
        assert!(
            matches!(cache.get(&client, 2, Duration::ZERO).await, Err(e) if e.code == connectrpc::ErrorCode::Unavailable)
        );
        assert!(slot.cached().await.is_none());
        assert!(
            cache
                .get(&client, 2, Duration::ZERO)
                .await
                .unwrap()
                .programs
                .is_empty()
        );
        assert!(slot.cached().await.is_some());
        task.await.unwrap();
    }
}
