use super::*;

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
        Response::ok(ListReservationsResponse {
            reservations: result.items.into_iter().map(program).collect(),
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
        let channels = device
            .client
            .list_channels(request.broadcasting_type)
            .await
            .map_err(sdk_error)?;
        let mut programs = device
            .client
            .get_program_guide(&channels)
            .await
            .map_err(sdk_error)?;
        programs.retain(|p| {
            p.start_time.is_none_or(|time| {
                time < end
                    && time.saturating_add(i64::from(p.duration_seconds.unwrap_or(0)).max(1))
                        > start
            })
        });
        programs.sort_by_key(|p| (p.start_time.unwrap_or(i64::MAX), p.service_id, p.id.clone()));
        let truncated = programs.len() > 256;
        programs.truncate(256);
        Response::ok(GetProgramGuideResponse {
            channels: channels.into_iter().map(channel).collect(),
            programs: programs.into_iter().map(program).collect(),
            truncated,
            ..Default::default()
        })
    }
}
