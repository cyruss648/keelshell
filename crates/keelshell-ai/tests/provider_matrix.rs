//! Controlled three-protocol provider acceptance matrix.
//!
//! Every case in this file is a local loopback fixture and is labelled
//! `LOOPBACK` in test output. It provides transport and parser evidence only.
//! It is not evidence about a production provider or an operator account.

use std::{error::Error, io, time::Duration};

use keelshell_ai::{
    AiError, AiErrorCategory, ContextDraft, ProviderClient, ProviderConfig, ProviderProtocol,
    RequestCancellation,
};
use tokio::{
    io::AsyncWriteExt,
    net::TcpListener,
    sync::oneshot,
    task::JoinHandle,
    time::{sleep, timeout},
};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const FIXTURE_LIMIT: Duration = Duration::from_secs(3);
const CLIENT_TIMEOUT: Duration = Duration::from_secs(2);
const RESPONSE_LIMIT: usize = 64 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FixtureCase {
    Success,
    ProviderError,
    RateLimited,
    Empty,
    ModelError,
    Timeout,
    Cancelled,
}

impl FixtureCase {
    fn label(self) -> &'static str {
        match self {
            Self::Success => "success",
            Self::ProviderError => "provider_error",
            Self::RateLimited => "rate_limited",
            Self::Empty => "empty",
            Self::ModelError => "model_error",
            Self::Timeout => "timeout",
            Self::Cancelled => "cancelled",
        }
    }
}

#[path = "support/provider_request.rs"]
mod provider_request;
use provider_request::{RecordedRequest, read_request};

struct Fixture {
    provider: ProviderConfig,
    recorded: oneshot::Receiver<RecordedRequest>,
    headers_sent: oneshot::Receiver<()>,
    task: JoinHandle<io::Result<()>>,
}

impl Fixture {
    async fn start(protocol: ProviderProtocol, case: FixtureCase) -> TestResult<Self> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let path = match protocol {
            ProviderProtocol::ChatCompletions => "/v1/chat/completions",
            ProviderProtocol::Responses => "/v1/responses",
            ProviderProtocol::AnthropicMessages => "/v1/messages",
        };
        let provider = ProviderConfig::new_with_protocol(
            &format!("http://{}{path}", listener.local_addr()?),
            "fixture-model",
            protocol,
        )?;
        let (record_send, recorded) = oneshot::channel();
        let (headers_send, headers_sent) = oneshot::channel();
        let body = response_body(protocol, case);
        let status = match case {
            FixtureCase::ProviderError => 503,
            FixtureCase::RateLimited => 429,
            _ => 200,
        };
        let delay = match case {
            FixtureCase::Timeout | FixtureCase::Cancelled => Duration::from_millis(400),
            _ => Duration::ZERO,
        };
        let task = tokio::spawn(async move {
            timeout(FIXTURE_LIMIT, async move {
                let (mut stream, _) = listener.accept().await?;
                let request = read_request(&mut stream).await?;
                let _ = record_send.send(request);
                let headers = format!(
                    "HTTP/1.1 {status} Fixture\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                if stream.write_all(headers.as_bytes()).await.is_err() {
                    return Ok(());
                }
                let _ = headers_send.send(());
                sleep(delay).await;
                let _ = stream.write_all(body.as_bytes()).await;
                Ok(())
            })
            .await
            .map_err(|_| io::Error::new(io::ErrorKind::TimedOut, "matrix fixture deadline"))?
        });
        Ok(Self {
            provider,
            recorded,
            headers_sent,
            task,
        })
    }

    async fn observed(&mut self) -> TestResult<RecordedRequest> {
        Ok(timeout(FIXTURE_LIMIT, &mut self.recorded).await??)
    }

    async fn wait_headers(&mut self) -> TestResult {
        timeout(FIXTURE_LIMIT, &mut self.headers_sent).await??;
        Ok(())
    }

    async fn finish(self) -> TestResult {
        timeout(FIXTURE_LIMIT, self.task).await???;
        Ok(())
    }
}

fn response_body(protocol: ProviderProtocol, case: FixtureCase) -> String {
    match case {
        FixtureCase::Success | FixtureCase::Timeout | FixtureCase::Cancelled => match protocol {
            ProviderProtocol::ChatCompletions => {
                r#"{"model":"fixture-model","choices":[{"message":{"content":"MATRIX-OK"}}]}"#.to_owned()
            }
            ProviderProtocol::Responses => {
                r#"{"model":"fixture-model","output":[{"type":"message","content":[{"type":"output_text","text":"MATRIX-OK"}]}]}"#.to_owned()
            }
            ProviderProtocol::AnthropicMessages => {
                r#"{"type":"message","role":"assistant","model":"fixture-model","content":[{"type":"text","text":"MATRIX-OK"}]}"#.to_owned()
            }
        },
        FixtureCase::ProviderError | FixtureCase::RateLimited => {
            "fixture provider error body must not escape".to_owned()
        }
        FixtureCase::Empty => match protocol {
            ProviderProtocol::ChatCompletions => r#"{"choices":[]}"#.to_owned(),
            ProviderProtocol::Responses => r#"{"output":[]}"#.to_owned(),
            ProviderProtocol::AnthropicMessages => {
                r#"{"type":"message","role":"assistant","content":[]}"#.to_owned()
            }
        },
        FixtureCase::ModelError => match protocol {
            ProviderProtocol::ChatCompletions => {
                r#"{"model":"invalid model","choices":[{"message":{"content":"MATRIX-OK"}}]}"#.to_owned()
            }
            ProviderProtocol::Responses => {
                r#"{"model":"invalid model","output":[{"type":"message","content":[{"type":"output_text","text":"MATRIX-OK"}]}]}"#.to_owned()
            }
            ProviderProtocol::AnthropicMessages => {
                r#"{"type":"message","role":"assistant","model":"invalid model","content":[{"type":"text","text":"MATRIX-OK"}]}"#.to_owned()
            }
        },
    }
}

fn protocols() -> [ProviderProtocol; 3] {
    [
        ProviderProtocol::ChatCompletions,
        ProviderProtocol::Responses,
        ProviderProtocol::AnthropicMessages,
    ]
}

fn prepared_request(provider: &ProviderConfig) -> Result<keelshell_ai::ApprovedRequest, AiError> {
    Ok(ContextDraft::new("matrix question")
        .add_selection("fixture", "loopback acceptance")
        .prepare(provider, &[], 4096)?
        .approve())
}

#[tokio::test]
async fn loopback_three_protocol_matrix_success_status_empty_and_model_error() -> TestResult {
    for protocol in protocols() {
        for case in [
            FixtureCase::Success,
            FixtureCase::ProviderError,
            FixtureCase::RateLimited,
            FixtureCase::Empty,
            FixtureCase::ModelError,
        ] {
            println!(
                "evidence=LOOPBACK protocol={protocol:?} case={}",
                case.label()
            );
            let mut fixture = Fixture::start(protocol, case).await?;
            let result = ProviderClient::new(CLIENT_TIMEOUT, RESPONSE_LIMIT)?
                .send_approved(
                    prepared_request(&fixture.provider)?,
                    None,
                    &RequestCancellation::new(),
                )
                .await;
            match case {
                FixtureCase::Success => assert_eq!(result?.text(), "MATRIX-OK"),
                FixtureCase::ProviderError => {
                    let error = match result {
                        Err(error) => error,
                        Ok(_) => {
                            return Err("provider error response unexpectedly succeeded".into());
                        }
                    };
                    assert_eq!(error, AiError::HttpStatus(503));
                    assert_eq!(error.category(), AiErrorCategory::ProviderUnavailable);
                }
                FixtureCase::RateLimited => {
                    let error = match result {
                        Err(error) => error,
                        Ok(_) => return Err("rate-limited response unexpectedly succeeded".into()),
                    };
                    assert_eq!(error, AiError::HttpStatus(429));
                    assert_eq!(error.category(), AiErrorCategory::RateLimited);
                }
                FixtureCase::Empty => {
                    assert!(matches!(result, Err(AiError::EmptyReply)))
                }
                FixtureCase::ModelError => {
                    assert!(matches!(result, Err(AiError::InvalidResponse)))
                }
                FixtureCase::Timeout | FixtureCase::Cancelled => unreachable!(),
            }
            let recorded = fixture.observed().await?;
            let path = match protocol {
                ProviderProtocol::ChatCompletions => "/v1/chat/completions",
                ProviderProtocol::Responses => "/v1/responses",
                ProviderProtocol::AnthropicMessages => "/v1/messages",
            };
            assert!(
                recorded
                    .headers
                    .starts_with(&format!("POST {path} HTTP/1.1"))
            );
            assert!(!recorded.body.is_empty());
            fixture.finish().await?;
        }
    }
    Ok(())
}

#[tokio::test]
async fn loopback_three_protocol_matrix_timeout_and_cancel_are_bounded() -> TestResult {
    for protocol in protocols() {
        for case in [FixtureCase::Timeout, FixtureCase::Cancelled] {
            println!(
                "evidence=LOOPBACK protocol={protocol:?} case={}",
                case.label()
            );
            let mut fixture = Fixture::start(protocol, case).await?;
            let cancellation = RequestCancellation::new();
            let client = ProviderClient::new(
                if case == FixtureCase::Timeout {
                    Duration::from_millis(60)
                } else {
                    CLIENT_TIMEOUT
                },
                RESPONSE_LIMIT,
            )?;
            let cancellation_for_task = cancellation.clone();
            let provider = fixture.provider.clone();
            let operation = tokio::spawn(async move {
                client
                    .send_approved(prepared_request(&provider)?, None, &cancellation_for_task)
                    .await
            });
            let recorded = fixture.observed().await?;
            assert!(recorded.headers.starts_with("POST "));
            assert!(!recorded.body.is_empty());
            if case == FixtureCase::Cancelled {
                fixture.wait_headers().await?;
            }
            let started = std::time::Instant::now();
            if case == FixtureCase::Cancelled {
                cancellation.cancel();
                assert!(matches!(operation.await?, Err(AiError::Cancelled)));
            } else {
                assert!(matches!(operation.await?, Err(AiError::Timeout)));
            }
            assert!(started.elapsed() < Duration::from_secs(1));
            fixture.finish().await?;
        }
    }
    Ok(())
}
