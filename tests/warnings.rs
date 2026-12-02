// clippy's allow-*-in-tests covers #[test] fns, not the helpers here.
#![allow(clippy::unwrap_used, clippy::expect_used)]

mod helpers;

use std::io;
use std::sync::{Arc, Mutex};

use helpers::*;
use serde_json::json;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::util::SubscriberInitExt;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Clone, Default)]
struct Logs(Arc<Mutex<Vec<u8>>>);

impl io::Write for Logs {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Logs {
    type Writer = Self;

    fn make_writer(&'a self) -> Self {
        self.clone()
    }
}

impl Logs {
    fn count(&self, level: &str, text: &str) -> usize {
        let out = String::from_utf8(self.0.lock().unwrap().clone()).unwrap();
        out.lines()
            .filter(|l| l.contains(level) && l.contains(text))
            .count()
    }
}

#[tokio::test]
async fn repeated_warning_logs_once_per_client() {
    let logs = Logs::default();
    let _guard = tracing_subscriber::fmt()
        .with_writer(logs.clone())
        .with_ansi(false)
        .with_max_level(LevelFilter::DEBUG)
        .finish()
        .set_default();

    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/transfers/t1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": transfer("t1", "APPROVAL_PENDING"),
            "requestId": "req_1",
            "warnings": [{ "code": "DEPRECATION", "message": "APPROVAL_PENDING is deprecated" }]
        })))
        .mount(&server)
        .await;

    let first = client(&server.uri());
    for _ in 0..3 {
        first.transfer(&"t1".into()).await.unwrap();
    }
    first.clone().transfer(&"t1".into()).await.unwrap();
    assert_eq!(logs.count("WARN", "sequence api warning"), 1);
    assert_eq!(logs.count("DEBUG", "sequence api warning (repeat)"), 3);

    client(&server.uri()).transfer(&"t1".into()).await.unwrap();
    assert_eq!(logs.count("WARN", "sequence api warning"), 2);
}
