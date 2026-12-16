use std::sync::Arc;

use connectrpc::{
    ConnectError, ConnectRpcService, Limits, RequestContext, Response, Router, ServiceRequest,
    ServiceResult,
};
use nasne_proto::nasne::v1::{ConnectivityService, EchoRequest, EchoResponse};

struct Connectivity;

#[allow(refining_impl_trait)]
impl ConnectivityService for Connectivity {
    async fn echo(
        &self,
        _ctx: RequestContext,
        request: ServiceRequest<'_, EchoRequest>,
    ) -> ServiceResult<EchoResponse> {
        if request.text.len() > 1024 {
            return Err(ConnectError::invalid_argument(
                "text exceeds 1024 UTF-8 bytes",
            ));
        }
        Response::ok(EchoResponse {
            text: request.text.to_string(),
            ..Default::default()
        })
    }
}

pub fn service() -> ConnectRpcService {
    ConnectRpcService::new(Router::new().add_service(Arc::new(Connectivity))).with_limits(
        Limits::default()
            .with_max_request_body_size(16 * 1024)
            .with_max_message_size(16 * 1024),
    )
}
