//! cloudbridge's HTTP transport over DexFiles' own ureq (rustls with ring, which builds with the
//! NDK), so no second TLS stack comes in. Requests run on blocking threads; a response body is
//! read on its own thread and handed over in chunks, so a large download never sits in memory.

use std::io::Read;
use std::pin::Pin;
use std::task::{Context, Poll};
use std::time::Duration;

use bytes::Bytes;
use cloudbridge_http::{Http, HttpError, Method, Request, Response};
use futures_core::Stream;
use tokio::sync::mpsc;

pub struct UreqHttp {
    agent: ureq::Agent,
}

impl UreqHttp {
    pub fn new() -> Self {
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(60 * 60)))
            .timeout_connect(Some(Duration::from_secs(20)))
            .http_status_as_error(false)
            .build()
            .into();
        UreqHttp { agent }
    }
}

fn method(m: Method) -> ureq::http::Method {
    match m {
        Method::Get => ureq::http::Method::GET,
        Method::Post => ureq::http::Method::POST,
        Method::Put => ureq::http::Method::PUT,
        Method::Patch => ureq::http::Method::PATCH,
        Method::Delete => ureq::http::Method::DELETE,
    }
}

fn transport(e: ureq::Error) -> HttpError {
    match e {
        ureq::Error::Timeout(_) => HttpError::Timeout,
        other => HttpError::Connect(other.to_string()),
    }
}

/// The chunks a reader thread sends.
struct Chunks(mpsc::Receiver<Result<Bytes, HttpError>>);

impl Stream for Chunks {
    type Item = Result<Bytes, HttpError>;

    fn poll_next(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Option<Self::Item>> {
        self.0.poll_recv(cx)
    }
}

#[async_trait::async_trait]
impl Http for UreqHttp {
    async fn send(&self, request: Request) -> Result<Response, HttpError> {
        let agent = self.agent.clone();
        let task = tokio::task::spawn_blocking(move || {
            let mut builder = ureq::http::Request::builder()
                .method(method(request.method))
                .uri(&request.url);
            for (name, value) in &request.headers {
                builder = builder.header(name, value);
            }
            let response = if request.body.is_empty() {
                let req = builder
                    .body(())
                    .map_err(|e| HttpError::Connect(e.to_string()))?;
                agent.run(req)
            } else {
                let req = builder
                    .body(request.body.to_vec())
                    .map_err(|e| HttpError::Connect(e.to_string()))?;
                agent.run(req)
            }
            .map_err(transport)?;
            let status = response.status().as_u16();
            let headers = response
                .headers()
                .iter()
                .filter_map(|(k, v)| Some((k.as_str().to_owned(), v.to_str().ok()?.to_owned())))
                .collect::<Vec<_>>();
            Ok::<_, HttpError>((status, headers, response.into_body()))
        });
        let (status, headers, mut body) = task
            .await
            .map_err(|e| HttpError::Connect(e.to_string()))??;
        let (tx, rx) = mpsc::channel(4);
        std::thread::spawn(move || {
            let mut reader = body.with_config().limit(u64::MAX).reader();
            let mut buf = vec![0u8; 256 * 1024];
            loop {
                let item = match reader.read(&mut buf) {
                    Ok(0) => return,
                    Ok(n) => Ok(Bytes::copy_from_slice(&buf[..n])),
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
                    Err(e) => Err(HttpError::Body(e.to_string())),
                };
                let failed = item.is_err();
                // The receiver went away (the read was dropped): stop reading.
                if tx.blocking_send(item).is_err() || failed {
                    return;
                }
            }
        });
        Ok(Response {
            status,
            headers,
            body: Box::pin(Chunks(rx)),
        })
    }
}
