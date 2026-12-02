//! The stand-in web server and zips for the `GET-NEW-GATEWAY.cmd` tests. The
//! server listens on 127.0.0.1 only and never asks for a sign-in.

#![cfg(windows)]

use std::fs;
use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::os::windows::fs::OpenOptionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use zip::write::SimpleFileOptions;

/// What the stand-in server does with a request.
#[derive(Clone)]
pub(super) enum Reply {
    /// Answers 200 with these bytes.
    Body(Vec<u8>),
    /// Takes the request and never answers.
    Silent,
    /// Sends the headers of a big file, then one byte every half second.
    Trickle,
    /// Like `Body`, but first opens (and holds, in the shared place) the
    /// file, as a Gateway starting up would.
    Lock(Vec<u8>, PathBuf, Held),
}

/// A file the stand-in server holds open without sharing.
pub(super) type Held = Arc<Mutex<Option<fs::File>>>;

/// Starts a stand-in server on 127.0.0.1 and returns the address to ask.
pub(super) fn serve(reply: Reply) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}/file.zip", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let Ok(mut stream) = stream else { continue };
            let body = match &reply {
                Reply::Body(body) => body.clone(),
                Reply::Lock(body, path, held) => {
                    let file = fs::OpenOptions::new()
                        .read(true)
                        .write(true)
                        .share_mode(0)
                        .open(path)
                        .unwrap();
                    *held.lock().unwrap() = Some(file);
                    body.clone()
                }
                Reply::Silent => {
                    std::thread::spawn(move || {
                        std::thread::sleep(Duration::from_secs(90));
                        drop(stream);
                    });
                    continue;
                }
                Reply::Trickle => {
                    std::thread::spawn(move || {
                        let head = concat!(
                            "HTTP/1.1 200 OK\r\n",
                            "Content-Length: 1000000\r\n",
                            "Connection: close\r\n\r\n"
                        );
                        let mut alive = stream.write_all(head.as_bytes()).is_ok();
                        for _ in 0..120 {
                            if !alive {
                                break;
                            }
                            std::thread::sleep(Duration::from_millis(500));
                            alive = stream.write_all(b"P").is_ok();
                        }
                    });
                    continue;
                }
            };
            {
                {
                    let mut seen = Vec::new();
                    let mut chunk = [0_u8; 1024];
                    while !seen.windows(4).any(|part| part == b"\r\n\r\n") {
                        match stream.read(&mut chunk) {
                            Ok(0) | Err(_) => break,
                            Ok(count) => seen.extend_from_slice(&chunk[..count]),
                        }
                    }
                    let head = format!(
                        "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        body.len()
                    );
                    let _ = stream.write_all(head.as_bytes());
                    let _ = stream.write_all(&body);
                }
            }
        }
    });
    address
}

/// A zip with these files.
pub(super) fn zip_of(files: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    for (name, bytes) in files {
        zip.start_file(*name, SimpleFileOptions::default()).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

/// The share kit's real zip, made from a stand-in Gateway.
pub(super) fn kit_zip(gateway: &[u8]) -> Vec<u8> {
    let kit = Path::new(env!("CARGO_MANIFEST_DIR")).join("share-kit");
    crate::share_kit::make_zip(gateway, &kit).unwrap().file
}
