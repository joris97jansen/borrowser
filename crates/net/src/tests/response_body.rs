use super::support::{HttpReply, TestHttpServer, collect_fetch_terminal};
use crate::{NetEvent, NetworkErrorKind, limits::resource_byte_limit, stream::stream_reader};
use core_types::ResourceKind;
use std::io::{self, Read};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};

#[test]
fn ai3_stream_exact_and_over_limit_counts_every_route() {
    for route in [ResourceKind::Html, ResourceKind::Css, ResourceKind::Image] {
        let cap = resource_byte_limit(route);
        for extra in [0, 1] {
            let total = Arc::new(Mutex::new(0));
            let observed = total.clone();
            let callback: Arc<dyn Fn(NetEvent) + Send + Sync> = Arc::new(move |event| {
                let NetEvent::Chunk { chunk, .. } = event else {
                    panic!("reader only delivers chunks")
                };
                assert!(chunk.iter().all(|&b| b == 0x80));
                *observed.lock().unwrap() += chunk.len();
            });
            let result = stream_reader(
                1,
                "https://fixture.test/",
                route,
                &Arc::new(AtomicBool::new(false)),
                &callback,
                &mut io::repeat(0x80).take((cap + extra) as u64),
            );
            assert_eq!(*total.lock().unwrap(), cap);
            let progress = if extra == 0 {
                result.ok().expect("exact limit completes")
            } else {
                let failure = result.expect_err("over limit fails");
                assert_eq!(
                    failure.kind,
                    NetworkErrorKind::ResourceLimit(crate::ResourceLimitKind::DecodedBody)
                );
                failure.body
            };
            assert_eq!(progress.delivered_bytes(), cap);
            assert!(progress.matches_route(route));
            assert_eq!(progress.limit_bytes(), cap);
        }
    }
}

struct Interrupted(bool);
impl Read for Interrupted {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        if self.0 {
            return Err(io::Error::other("private backend detail"));
        }
        self.0 = true;
        bytes[..3].copy_from_slice(&[0, 0xff, 0x80]);
        Ok(3)
    }
}

#[test]
fn ai3_stream_partial_interruption_and_typed_cancellation_keep_counts() {
    for cancel in [false, true] {
        let token = Arc::new(AtomicBool::new(false));
        let delivered = Arc::new(Mutex::new(Vec::new()));
        let observed = delivered.clone();
        let flag = token.clone();
        let callback: Arc<dyn Fn(NetEvent) + Send + Sync> = Arc::new(move |event| {
            if let NetEvent::Chunk { chunk, .. } = event {
                observed.lock().unwrap().extend(chunk);
                if cancel {
                    flag.store(true, Ordering::Relaxed);
                }
            }
        });
        let failure = stream_reader(
            1,
            "https://fixture.test/",
            ResourceKind::Css,
            &token,
            &callback,
            &mut Interrupted(false),
        )
        .expect_err("terminal failure");
        assert_eq!(
            failure.kind,
            if cancel {
                NetworkErrorKind::Cancelled
            } else {
                NetworkErrorKind::Read
            }
        );
        assert_eq!(failure.body.delivered_bytes(), 3);
        assert!(failure.body.matches_route(ResourceKind::Css));
        assert_eq!(*delivered.lock().unwrap(), [0, 0xff, 0x80]);
    }
}

#[test]
fn ai3_real_reader_failure_retains_http_error_metadata_and_partial_bytes() {
    let server = TestHttpServer::spawn(|_| {
        HttpReply::truncated("500 Internal Server Error", b"partial".to_vec(), 12)
    });
    let result = collect_fetch_terminal(
        server.url("/truncated"),
        ResourceKind::Html,
        crate::HttpClientPolicy::default(),
    );
    assert_eq!(result.body, b"partial");
    assert!(result.done.is_none());
    let start = result.start.expect("acquired metadata");
    let failure = result.error.expect("read failure");
    assert_eq!(failure.error_kind, NetworkErrorKind::MalformedResponse);
    assert_eq!(failure.status_code, Some(500));
    assert_eq!(failure.response.as_ref(), Some(&start.response));
    assert_eq!(failure.body.unwrap().delivered_bytes(), result.body.len());
    assert_eq!(
        start.response.headers().values("Content-Length").next(),
        Some(b"12".as_slice())
    );
}

struct SingleByte(usize);
impl Read for SingleByte {
    fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
        if self.0 == 0 {
            return Ok(0);
        }
        self.0 -= 1;
        out[0] = 91;
        Ok(1)
    }
}

#[test]
fn ak4_image_short_read_queue_bound() {
    for (route, len, expected) in [
        (ResourceKind::Image, 32768, vec![32768]),
        (ResourceKind::Image, 65537, vec![32768, 32768, 1]),
        (ResourceKind::Css, 3, vec![1, 1, 1]),
        (ResourceKind::Html, 3, vec![1, 1, 1]),
    ] {
        let sizes = Arc::new(Mutex::new(Vec::new()));
        let observed = sizes.clone();
        let cb: Arc<dyn Fn(NetEvent) + Send + Sync> = Arc::new(move |event| {
            let NetEvent::Chunk { chunk, url, .. } = event else {
                panic!()
            };
            assert_eq!(url, "https://a.test/#image");
            assert!(chunk.iter().all(|b| *b == 91));
            observed.lock().unwrap().push(chunk.len());
        });
        let result = stream_reader(
            3,
            "https://a.test/#image",
            route,
            &Arc::new(AtomicBool::new(false)),
            &cb,
            &mut SingleByte(len),
        )
        .unwrap_or_else(|failure| panic!("unexpected stream failure {:?}", failure.kind));
        assert_eq!(result.delivered_bytes(), len);
        assert_eq!(*sizes.lock().unwrap(), expected);
    }
    assert_eq!(
        resource_byte_limit(ResourceKind::Image).div_ceil(32768),
        640
    );
}

#[test]
fn ak4_image_tail_failure_and_cancellation() {
    struct CancelShortRead(Arc<AtomicBool>);
    impl Read for CancelShortRead {
        fn read(&mut self, out: &mut [u8]) -> io::Result<usize> {
            assert!(
                !self.0.swap(true, Ordering::Relaxed),
                "read beyond cancellation"
            );
            out[0] = 42;
            Ok(1)
        }
    }
    let token = Arc::new(AtomicBool::new(false));
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let output = bytes.clone();
    let cb: Arc<dyn Fn(NetEvent) + Send + Sync> = Arc::new(move |event| {
        let NetEvent::Chunk { chunk, .. } = event else {
            panic!()
        };
        output.lock().unwrap().extend(chunk);
    });
    let failure = stream_reader(
        1,
        "x",
        ResourceKind::Image,
        &token,
        &cb,
        &mut CancelShortRead(token.clone()),
    )
    .unwrap_err();
    assert_eq!(failure.kind, NetworkErrorKind::Cancelled);
    assert_eq!(failure.body.delivered_bytes(), 1);
    assert_eq!(*bytes.lock().unwrap(), [42]);
    for fault in [true, false] {
        let token = Arc::new(AtomicBool::new(false));
        let flag = token.clone();
        let bytes = Arc::new(Mutex::new(Vec::new()));
        let seen = bytes.clone();
        let cb: Arc<dyn Fn(NetEvent) + Send + Sync> = Arc::new(move |event| {
            let NetEvent::Chunk { chunk, .. } = event else {
                panic!()
            };
            seen.lock().unwrap().extend(chunk);
            flag.store(true, Ordering::Relaxed);
        });
        let failure = if fault {
            stream_reader(
                1,
                "x",
                ResourceKind::Image,
                &token,
                &cb,
                &mut Interrupted(false),
            )
        } else {
            stream_reader(
                1,
                "x",
                ResourceKind::Image,
                &token,
                &cb,
                &mut &[0u8, 255, 128][..],
            )
        }
        .unwrap_err();
        assert_eq!(
            failure.kind,
            if fault {
                NetworkErrorKind::Read
            } else {
                NetworkErrorKind::Cancelled
            }
        );
        assert_eq!(failure.body.delivered_bytes(), 3);
        assert_eq!(*bytes.lock().unwrap(), [0, 255, 128]);
    }
}
