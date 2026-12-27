//! Uploaded files, addressed by key and never by
//! local path, so the backend is a setting (`STORAGE_DRIVER`): `fs` writes
//! below `STORAGE_PATH`, a directory all replicas must share, and `s3` talks to
//! any S3-compatible object store (docu/feat/multi-node/02_plan.md E6).

use std::collections::BTreeMap;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use acta_rules::i18n::Text;
use bytes::{Bytes, BytesMut};
use futures::stream::BoxStream;
use futures::{StreamExt, TryStreamExt};
use hmac::{Hmac, KeyInit, Mac};
use http::header::{AUTHORIZATION, CONTENT_LENGTH, CONTENT_TYPE, HOST};
use http::{Method, StatusCode};
use sha2::{Digest, Sha256};
use tokio_util::io::ReaderStream;
use url::Url;

use crate::{Error, Result, config};

pub fn document_key(id: &str) -> String {
    format!("documents/{id}")
}

pub fn screenshot_key(id: &str) -> String {
    format!("screenshots/{id}.jpg")
}

/// `ext` with its dot.
pub fn logo_key(org_id: &str, ext: &str) -> String {
    format!("logos/{org_id}{ext}")
}

/// The screenshot of a person's report (specs/014 US5).
pub fn report_screenshot_key(report_id: &str) -> String {
    format!("reports/{report_id}")
}

/// `organizations.logo_path` held an absolute file path before it held a key.
pub fn logo_key_from_path(logo_path: &str) -> String {
    if logo_path.starts_with("logos/") {
        return logo_path.to_owned();
    }
    format!("logos/{}", logo_path.rsplit(['/', '\\']).next().unwrap_or_default())
}

/// A stored file: its length and its bytes, read as they are taken.
pub struct Object {
    pub len: u64,
    pub body: BoxStream<'static, io::Result<Bytes>>,
}

impl Object {
    /// The whole file in memory; for small ones.
    pub async fn bytes(self) -> Result<Bytes> {
        let mut all = BytesMut::with_capacity(usize::try_from(self.len)?);
        let mut body = self.body;
        while let Some(chunk) = body.try_next().await? {
            all.extend_from_slice(&chunk);
        }
        Ok(all.freeze())
    }
}

/// Cheap to clone.
#[derive(Clone)]
pub struct Storage(Arc<Driver>);

enum Driver {
    Fs(PathBuf),
    S3(S3),
}

impl Storage {
    pub fn new(config: &config::Storage, http: reqwest::Client) -> Result<Self> {
        Ok(Self(Arc::new(match config {
            config::Storage::Fs { path } => Driver::Fs(path.clone()),
            config::Storage::S3(s3) => Driver::S3(S3::new(s3.clone(), http)?),
        })))
    }

    pub async fn put(&self, key: &str, data: Bytes, content_type: &str) -> Result<()> {
        let key = checked(key)?;
        match &*self.0 {
            Driver::Fs(root) => {
                let path = root.join(key);
                // On a thread of its own the write ends even when the caller is gone.
                Ok(tokio::task::spawn_blocking(move || write(&path, &data)).await??)
            }
            Driver::S3(s3) => s3.put(key, data, content_type).await,
        }
    }

    /// `None` if there is no object under this key.
    pub async fn get(&self, key: &str) -> Result<Option<Object>> {
        let key = checked(key)?;
        match &*self.0 {
            Driver::Fs(root) => {
                let Some(file) = present(tokio::fs::File::open(root.join(key)).await)? else {
                    return Ok(None);
                };
                let len = file.metadata().await?.len();
                Ok(Some(Object { len, body: ReaderStream::with_capacity(file, 64 * 1024).boxed() }))
            }
            Driver::S3(s3) => s3.get(key).await,
        }
    }

    /// Succeeds if there is no object under this key.
    pub async fn delete(&self, key: &str) -> Result<()> {
        let key = checked(key)?;
        match &*self.0 {
            Driver::Fs(root) => Ok(present(tokio::fs::remove_file(root.join(key)).await).map(|_| ())?),
            Driver::S3(s3) => s3.delete(key).await,
        }
    }
}

/// A key names something below the root: no empty or dotted segment, and
/// nothing Windows reads as a separator, a drive or a stream.
fn checked(key: &str) -> Result<&str> {
    let below = key.split('/').all(|s| !s.trim_matches(['.', ' ']).is_empty());
    if below && !key.contains(['\\', ':', '\0']) {
        Ok(key)
    } else {
        Err(Error::fault(format!("Invalid storage key: {key}")))
    }
}

fn present<T>(result: io::Result<T>) -> io::Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Beside the target and then renamed, so nobody reads half a file and a failed
/// write leaves the old one.
fn write(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let part = path.with_file_name(format!(".{}.part", uuid::Uuid::new_v4()));
    let written = std::fs::File::create_new(&part)
        .and_then(|mut file| {
            file.write_all(data)?;
            file.sync_all()
        })
        .and_then(|()| std::fs::rename(&part, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    written
}

/// A busy store (5xx, 429) is asked again this often, after a random part of
/// 50 ms, 100 ms, 200 ms … (the behaviour of `aws4fetch`).
const RETRIES: u32 = 10;
const FIRST_RETRY_MS: f64 = 50.0;

/// The S3 API over signed requests, no SDK.
struct S3 {
    config: config::S3,
    /// The bucket, without a slash at the end.
    base: String,
    http: reqwest::Client,
}

impl S3 {
    fn new(config: config::S3, http: reqwest::Client) -> Result<Self> {
        let endpoint = if config.endpoint.is_empty() {
            format!("https://s3.{}.amazonaws.com", config.region)
        } else {
            config.endpoint.clone()
        };
        let web = Url::parse(&endpoint).is_ok_and(|u| u.has_host() && matches!(u.scheme(), "http" | "https"));
        if !web {
            return Err(Error::invalid(Text::fixed(format!(
                "S3_ENDPOINT \"{endpoint}\" is not an http(s) address"
            ))));
        }
        let base = if config.force_path_style {
            format!("{endpoint}/{}", config.bucket)
        } else {
            endpoint.replacen("://", &format!("://{}.", config.bucket), 1)
        };
        Ok(Self { config, base, http })
    }

    async fn put(&self, key: &str, data: Bytes, content_type: &str) -> Result<()> {
        let response = self.send(Method::PUT, key, Some((data, content_type))).await?;
        if response.status().is_success() { Ok(()) } else { Err(failed("PUT", key, response).await) }
    }

    async fn get(&self, key: &str) -> Result<Option<Object>> {
        let response = self.send(Method::GET, key, None).await?;
        if response.status() == StatusCode::NOT_FOUND {
            return Ok(None);
        }
        if !response.status().is_success() {
            return Err(failed("GET", key, response).await);
        }
        Ok(Some(match response.content_length() {
            Some(len) => Object { len, body: response.bytes_stream().map_err(io::Error::other).boxed() },
            // A proxy in between dropped the length, which the callers need.
            None => {
                let all = response.bytes().await?;
                Object { len: all.len() as u64, body: futures::stream::iter([Ok(all)]).boxed() }
            }
        }))
    }

    async fn delete(&self, key: &str) -> Result<()> {
        let response = self.send(Method::DELETE, key, None).await?;
        if response.status().is_success() || response.status() == StatusCode::NOT_FOUND {
            Ok(())
        } else {
            Err(failed("DELETE", key, response).await)
        }
    }

    async fn send(
        &self,
        method: Method,
        key: &str,
        body: Option<(Bytes, &str)>,
    ) -> Result<reqwest::Response> {
        let data = body.as_ref().map(|(data, _)| data.clone()).unwrap_or_default();
        // Up to 100 MB, too long for a thread that serves requests.
        let payload = tokio::task::spawn_blocking(move || hex::encode(Sha256::digest(&data))).await?;
        let mut attempt = 0;
        loop {
            let request = self.request(&method, key, body.clone(), &payload, jiff::Timestamp::now())?;
            let response = self.http.execute(request).await?;
            let status = response.status();
            let busy = status.is_server_error() || status == StatusCode::TOO_MANY_REQUESTS;
            if !busy || attempt == RETRIES {
                return Ok(response);
            }
            let wait = rand::random::<f64>() * FIRST_RETRY_MS * f64::from(1_u32 << attempt);
            tokio::time::sleep(Duration::from_secs_f64(wait / 1000.0)).await;
            attempt += 1;
        }
    }

    fn request(
        &self,
        method: &Method,
        key: &str,
        body: Option<(Bytes, &str)>,
        payload: &str,
        at: jiff::Timestamp,
    ) -> Result<reqwest::Request> {
        let url = Url::parse(&format!("{}/{}", self.base, encoded(&format!("{}{key}", self.config.prefix))))?;
        let host = match (url.host_str().unwrap_or_default(), url.port()) {
            (host, Some(port)) => format!("{host}:{port}"),
            (host, None) => host.to_owned(),
        };
        let signed = BTreeMap::from([
            (HOST.as_str(), host),
            ("x-amz-content-sha256", payload.to_owned()),
            ("x-amz-date", at.strftime("%Y%m%dT%H%M%SZ").to_string()),
        ]);
        let authorization = authorization(&self.config, method, url.path(), &signed)?;
        let mut request = self.http.request(method.clone(), url).header(AUTHORIZATION, authorization);
        for (name, value) in signed {
            request = request.header(name, value);
        }
        if let Some((data, content_type)) = body {
            // Said even for an empty file: S3 answers 411 without it.
            request =
                request.header(CONTENT_LENGTH, data.len()).header(CONTENT_TYPE, content_type).body(data);
        }
        Ok(request.build()?)
    }
}

async fn failed(operation: &str, key: &str, response: reqwest::Response) -> Error {
    let status = response.status().as_u16();
    let text: String = response.text().await.unwrap_or_default().chars().take(200).collect();
    Error::fault(format!("S3 {operation} {key}: HTTP {status} {text}"))
}

/// Percent-encoded as Signature Version 4 wants the path: all but unreserved
/// characters and the slash. The address uses the same form, so both agree.
fn encoded(key: &str) -> String {
    let mut out = String::with_capacity(key.len());
    for b in key.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'/' => out.push(b.into()),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// The `Authorization` header of a request without a query (Signature Version
/// 4). `headers` are the signed ones by lower-case name; the date and the hash
/// of the body are read from them.
fn authorization(
    s3: &config::S3,
    method: &Method,
    path: &str,
    headers: &BTreeMap<&str, String>,
) -> Result<String> {
    let value = |name: &str| headers.get(name).map_or("", String::as_str);
    let at = value("x-amz-date");
    let day = at.get(..8).unwrap_or_default();
    let lines: String = headers.iter().map(|(name, value)| format!("{name}:{value}\n")).collect();
    let names = headers.keys().copied().collect::<Vec<_>>().join(";");
    let canonical = format!("{method}\n{path}\n\n{lines}\n{names}\n{}", value("x-amz-content-sha256"));

    let scope = format!("{day}/{}/s3/aws4_request", s3.region);
    let to_sign = format!("AWS4-HMAC-SHA256\n{at}\n{scope}\n{}", hex::encode(Sha256::digest(canonical)));
    let mut key = format!("AWS4{}", s3.secret_access_key).into_bytes();
    for part in [day, &s3.region, "s3", "aws4_request", &to_sign] {
        let mut mac = Hmac::<Sha256>::new_from_slice(&key)?;
        mac.update(part.as_bytes());
        key = mac.finalize().into_bytes().to_vec();
    }
    Ok(format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={}",
        s3.access_key_id,
        hex::encode(key)
    ))
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::collections::hash_map::Entry;
    use std::sync::Mutex;

    use axum::extract::{Request, State};
    use axum::response::{IntoResponse, Response};

    use super::*;

    fn fs(name: &str) -> (Storage, PathBuf) {
        let root = std::env::temp_dir().join(format!("acta-storage-{name}-{}", uuid::Uuid::new_v4()));
        let config = config::Storage::Fs { path: root.clone() };
        (Storage::new(&config, reqwest::Client::new()).unwrap(), root)
    }

    async fn read(storage: &Storage, key: &str) -> Option<Bytes> {
        let object = storage.get(key).await.unwrap()?;
        let len = object.len;
        let bytes = object.bytes().await.unwrap();
        assert_eq!(bytes.len() as u64, len);
        Some(bytes)
    }

    #[tokio::test]
    async fn files_are_written_replaced_streamed_and_deleted() {
        let (storage, root) = fs("rw");
        let key = document_key("doc-1");
        assert!(storage.get(&key).await.unwrap().is_none());
        storage.delete(&key).await.unwrap();

        storage.put(&key, Bytes::from_static(b"old"), "text/plain").await.unwrap();
        let before = storage.get(&key).await.unwrap().unwrap();
        let big = Bytes::from(vec![7; 300_000]);
        storage.put(&key, big.clone(), "text/plain").await.unwrap();
        // Who reads while the file is replaced gets the old one whole.
        assert_eq!(before.bytes().await.unwrap(), "old");
        assert_eq!(read(&storage, &key).await.unwrap(), big);
        let names: Vec<_> =
            std::fs::read_dir(root.join("documents")).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, ["doc-1"], "no part file stays behind");

        storage.delete(&key).await.unwrap();
        assert!(storage.get(&key).await.unwrap().is_none());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[tokio::test]
    async fn no_key_leaves_the_root() {
        let (storage, root) = fs("keys");
        let outside = root.with_extension("outside");
        std::fs::write(&outside, "secret").unwrap();
        let name = outside.file_name().unwrap().to_str().unwrap();
        let absolute = outside.to_str().unwrap();
        for key in [
            &format!("../{name}"),
            &format!("documents/../../{name}"),
            &format!("..\\{name}"),
            &format!("documents\\..\\..\\{name}"),
            absolute,
            &absolute.replace('\\', "/"),
            "/etc/passwd",
            "\\\\server\\share\\x",
            "C:x",
            "documents/x:stream",
            "documents//x",
            "documents/.. /x",
            "documents/",
            ".",
            "",
        ] {
            assert!(storage.get(key).await.is_err(), "get {key}");
            assert!(storage.put(key, Bytes::new(), "text/plain").await.is_err(), "put {key}");
            assert!(storage.delete(key).await.is_err(), "delete {key}");
        }
        assert_eq!(std::fs::read(&outside).unwrap(), b"secret");
        assert!(!root.exists());
        std::fs::remove_file(outside).unwrap();
    }

    #[test]
    fn logo_paths_from_before_keys() {
        assert_eq!(logo_key("org-1", ".png"), "logos/org-1.png");
        for (path, key) in [
            ("logos/org-1.png", "logos/org-1.png"),
            ("/data/uploads/logos/org-1.png", "logos/org-1.png"),
            ("C:\\acta\\uploads\\logos\\org-1.png", "logos/org-1.png"),
        ] {
            assert_eq!(logo_key_from_path(path), key);
        }
    }

    fn s3(endpoint: &str, force_path_style: bool) -> config::S3 {
        config::S3 {
            endpoint: endpoint.into(),
            region: "us-east-1".into(),
            bucket: "examplebucket".into(),
            access_key_id: "AKIAIOSFODNN7EXAMPLE".into(),
            secret_access_key: "wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY".into(),
            force_path_style,
            prefix: String::new(),
        }
    }

    /// "GET Object" and "PUT Object" of AWS's examples of signature calculations
    /// (Signature Version 4, authorization header).
    #[test]
    fn the_signatures_aws_publishes() {
        let empty = hex::encode(Sha256::digest(b""));
        let get = BTreeMap::from([
            ("host", "examplebucket.s3.amazonaws.com".to_owned()),
            ("range", "bytes=0-9".to_owned()),
            ("x-amz-content-sha256", empty),
            ("x-amz-date", "20130524T000000Z".to_owned()),
        ]);
        assert_eq!(
            authorization(&s3("", false), &Method::GET, "/test.txt", &get).unwrap(),
            "AWS4-HMAC-SHA256 Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request, \
             SignedHeaders=host;range;x-amz-content-sha256;x-amz-date, \
             Signature=f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41"
        );

        let put = BTreeMap::from([
            ("date", "Fri, 24 May 2013 00:00:00 GMT".to_owned()),
            ("host", "examplebucket.s3.amazonaws.com".to_owned()),
            ("x-amz-content-sha256", hex::encode(Sha256::digest(b"Welcome to Amazon S3."))),
            ("x-amz-date", "20130524T000000Z".to_owned()),
            ("x-amz-storage-class", "REDUCED_REDUNDANCY".to_owned()),
        ]);
        let path = format!("/{}", encoded("test$file.text"));
        let signed = authorization(&s3("", false), &Method::PUT, &path, &put).unwrap();
        assert!(
            signed.ends_with("Signature=98ad721746da40c64f1a55b78f14c238d841ea1380cd77a1b5971af0ece108bd"),
            "{signed}"
        );
    }

    #[test]
    fn addresses_of_both_styles() {
        let url = |mut config: config::S3, prefix: &str, key: &str| {
            config.prefix = prefix.into();
            let s3 = S3::new(config, reqwest::Client::new()).unwrap();
            let request = s3.request(&Method::GET, key, None, "", jiff::Timestamp::UNIX_EPOCH).unwrap();
            assert_eq!(request.headers()["x-amz-date"], "19700101T000000Z");
            (request.url().to_string(), request.headers()["host"].to_str().unwrap().to_owned())
        };
        let pair = |url: &str, host: &str| (url.to_owned(), host.to_owned());
        assert_eq!(
            url(s3("", false), "", "documents/doc-1"),
            pair(
                "https://examplebucket.s3.us-east-1.amazonaws.com/documents/doc-1",
                "examplebucket.s3.us-east-1.amazonaws.com"
            )
        );
        assert_eq!(
            url(s3("http://rustfs:9000", true), "acta/", "logos/ä b(1).png"),
            pair("http://rustfs:9000/examplebucket/acta/logos/%C3%A4%20b%281%29.png", "rustfs:9000")
        );
        assert_eq!(
            url(s3("https://store.test:443", false), "a/", "reports/r"),
            pair("https://examplebucket.store.test/a/reports/r", "examplebucket.store.test")
        );
        for bad in ["rustfs:9000", "file:///data", "http://"] {
            assert!(S3::new(s3(bad, true), reqwest::Client::new()).is_err(), "{bad}");
        }
    }

    /// Stands in for a store: keeps objects by path, checks the hash and the
    /// length, and is busy for the first request of each path.
    type Objects = Arc<Mutex<HashMap<String, Option<(Bytes, String)>>>>;

    async fn fake(State(objects): State<Objects>, request: Request) -> Response {
        let path = request.uri().path().to_owned();
        let headers = request.headers().clone();
        let header = |name: &str| headers.get(name).map(|v| v.to_str().unwrap());
        assert!(
            header("authorization").unwrap().contains("SignedHeaders=host;x-amz-content-sha256;x-amz-date,")
        );
        let method = request.method().clone();
        let body = axum::body::to_bytes(request.into_body(), usize::MAX).await.unwrap();
        assert_eq!(header("x-amz-content-sha256").unwrap(), hex::encode(Sha256::digest(&body)));

        let mut objects = objects.lock().unwrap();
        if let Entry::Vacant(first) = objects.entry(path.clone()) {
            first.insert(None);
            return StatusCode::SERVICE_UNAVAILABLE.into_response();
        }
        match method {
            Method::PUT => {
                assert_eq!(header("content-length").unwrap(), body.len().to_string());
                objects.insert(path, Some((body, header("content-type").unwrap().to_owned())));
                StatusCode::OK.into_response()
            }
            Method::DELETE => {
                objects.insert(path, None);
                StatusCode::NO_CONTENT.into_response()
            }
            _ if path.ends_with("denied") => (StatusCode::FORBIDDEN, "AccessDenied").into_response(),
            _ => match objects.get(&path).cloned().flatten() {
                Some((body, _)) => body.into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            },
        }
    }

    #[tokio::test]
    async fn requests_to_a_store() {
        let objects = Objects::default();
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let endpoint = format!("http://{}", listener.local_addr().unwrap());
        let router = axum::Router::new().fallback(fake).with_state(objects.clone());
        tokio::spawn(async { axum::serve(listener, router).await });
        let storage =
            Storage::new(&config::Storage::S3(s3(&endpoint, true)), reqwest::Client::new()).unwrap();

        let key = document_key("doc-1");
        assert!(read(&storage, &key).await.is_none());
        for data in [Bytes::from(vec![7; 300_000]), Bytes::new()] {
            storage.put(&key, data.clone(), "image/png").await.unwrap();
            let stored = objects.lock().unwrap()["/examplebucket/documents/doc-1"].clone();
            assert_eq!(stored.unwrap(), (data.clone(), "image/png".to_owned()));
            assert_eq!(read(&storage, &key).await.unwrap(), data);
        }
        storage.delete(&key).await.unwrap();
        assert!(read(&storage, &key).await.is_none());

        let refused = storage.get("denied").await.err().unwrap().to_string();
        assert_eq!(refused, "S3 GET denied: HTTP 403 AccessDenied");
    }
}
