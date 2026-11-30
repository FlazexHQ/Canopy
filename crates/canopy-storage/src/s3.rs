//! S3 compatible object storage through the Signature Version 4 REST API.

use std::fmt::Write;

use canopy_protocol::{CanopyError, ErrorCode};
pub use canopy_sigv4::{Credentials as S3Credentials, SignInput, SignedRequest};
use canopy_sigv4::{encode_uri as aws_encode, sha256};
use futures_util::stream;
use reqwest::{Client, Method, Response, Url};
use time::OffsetDateTime;

use crate::backend::{BoxFuture, ByteRange, ByteStream, StorageBackend, UploadedPart};

/// Configuration for AWS S3 or an S3 compatible endpoint.
pub struct S3Options {
    /// Custom endpoint, defaulting to the regional AWS endpoint.
    pub endpoint: Option<String>,
    /// Region used to sign requests.
    pub region: String,
    /// Bucket that stores the objects.
    pub bucket: String,
    /// Credentials used to sign requests.
    pub credentials: S3Credentials,
    /// Use path addressing. Defaults to true for custom endpoints.
    pub force_path_style: Option<bool>,
    /// Prefix prepended verbatim to every object key.
    pub prefix: String,
    /// Backend name, defaulting to `s3`.
    pub kind: Option<String>,
}

/// Configuration for a Cloudflare R2 bucket.
pub struct R2Options {
    /// The 32 digit hexadecimal Cloudflare account ID.
    pub account_id: String,
    /// The optional bucket jurisdiction.
    pub jurisdiction: Option<String>,
    /// Bucket that stores the objects.
    pub bucket: String,
    /// Access key ID of an R2 API token.
    pub access_key_id: String,
    /// Secret access key of an R2 API token.
    pub secret_access_key: String,
    /// Prefix prepended verbatim to every object key.
    pub prefix: String,
}

/// Signs an S3 request at the supplied UTC instant.
pub fn sign_request(input: SignInput<'_>) -> Result<SignedRequest, CanopyError> {
    canopy_sigv4::sign_request(input, true)
}

fn authority(url: &Url) -> &str {
    &url[url::Position::BeforeHost..url::Position::AfterPort]
}

fn unavailable(message: impl Into<String>) -> CanopyError {
    CanopyError::new(ErrorCode::Unavailable, message)
}

fn unreachable_store() -> CanopyError {
    unavailable("The object store is unreachable")
}

fn xml_value<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    xml.match_indices(&open).find_map(|(index, _)| {
        let tail = &xml[index + open.len()..];
        let first_tag = tail.find('<')?;
        tail[first_tag..].starts_with(&close).then_some(&tail[..first_tag])
    })
}

fn xml_escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

async fn response_text(response: Response) -> Result<String, CanopyError> {
    let bytes = response.bytes().await.map_err(|_| unreachable_store())?;
    Ok(String::from_utf8_lossy(bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(&bytes)).into_owned())
}

/// AWS S3, MinIO and Cloudflare R2 storage using signed HTTP requests.
pub struct S3Backend {
    options: S3Options,
    endpoint: Url,
    path_style: bool,
    client: Client,
}

struct Request<'a> {
    query: &'a [(&'a str, &'a str)],
    header: Option<(&'a str, &'a str)>,
    body: Option<Vec<u8>>,
    expect: &'a [u16],
}

impl Default for Request<'_> {
    fn default() -> Self {
        Self { query: &[], header: None, body: None, expect: &[200] }
    }
}

impl S3Backend {
    /// Opens an AWS S3 or S3 compatible backend.
    pub fn new(options: S3Options) -> Result<Self, CanopyError> {
        let path_style = options.force_path_style.unwrap_or(options.endpoint.is_some());
        if !path_style && !valid_virtual_bucket(&options.bucket) {
            return Err(CanopyError::invalid_query("Invalid bucket name for S3 virtual host addressing"));
        }
        let endpoint = options
            .endpoint
            .clone()
            .unwrap_or_else(|| format!("https://s3.{}.amazonaws.com", options.region));
        let endpoint =
            Url::parse(&endpoint).map_err(|_| CanopyError::invalid_query("Invalid object store endpoint"))?;
        if !matches!(endpoint.scheme(), "http" | "https") {
            return Err(CanopyError::invalid_query("Invalid object store endpoint"));
        }
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .retry(reqwest::retry::never())
            .build()
            .map_err(|_| unreachable_store())?;
        Ok(Self { options, endpoint, path_style, client })
    }

    /// Opens Cloudflare R2 with path addressing and the `auto` signing region.
    pub fn r2(options: R2Options) -> Result<Self, CanopyError> {
        if options.account_id.len() != 32 || !options.account_id.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(CanopyError::invalid_query("An R2 account id is 32 hexadecimal characters"));
        }
        let jurisdiction = options.jurisdiction.as_deref().map_or_else(
            || Ok(String::new()),
            |value| {
                if value.is_empty() || !value.bytes().all(|b| b.is_ascii_lowercase()) {
                    return Err(CanopyError::invalid_query(
                        "An R2 jurisdiction is a lower case word such as eu",
                    ));
                }
                Ok(format!(".{value}"))
            },
        )?;
        Self::new(S3Options {
            endpoint: Some(format!("https://{}{jurisdiction}.r2.cloudflarestorage.com", options.account_id)),
            region: "auto".into(),
            bucket: options.bucket,
            credentials: S3Credentials {
                access_key_id: options.access_key_id,
                secret_access_key: options.secret_access_key,
                session_token: None,
            },
            force_path_style: Some(true),
            prefix: options.prefix,
            kind: Some("r2".into()),
        })
    }

    /// Builds the same object URL used for HTTP requests and signing.
    pub fn object_url(&self, key: &str, query: &[(&str, &str)]) -> Result<Url, CanopyError> {
        let path = format!("{}{key}", self.options.prefix);
        if path.split('/').any(|segment| matches!(segment, "." | "..")) {
            return Err(CanopyError::invalid_query("The object key contains a relative path segment"));
        }
        let encoded = aws_encode(&path, true);
        let endpoint = &self.endpoint;
        let bucket = &self.options.bucket;
        let base = if self.path_style {
            let path = endpoint.path().strip_suffix('/').unwrap_or(endpoint.path());
            format!(
                "{}{path}/{}/{encoded}",
                endpoint.origin().ascii_serialization(),
                aws_encode(bucket, false)
            )
        } else {
            format!("{}://{bucket}.{}/{encoded}", endpoint.scheme(), authority(endpoint))
        };
        let mut url =
            Url::parse(&base).map_err(|_| CanopyError::invalid_query("Invalid object store URL"))?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query.iter().copied());
        }
        Ok(url)
    }

    async fn request(&self, method: Method, key: &str, init: Request<'_>) -> Result<Response, CanopyError> {
        let url = self.object_url(key, init.query)?;
        let payload_hash = sha256(init.body.as_deref().unwrap_or_default());
        let signed = sign_request(SignInput {
            method: method.as_str(),
            url: &url,
            headers: init.header.into_iter().map(|(name, value)| (name.into(), value.into())).collect(),
            payload_hash: &payload_hash,
            region: &self.options.region,
            service: "s3",
            credentials: &self.options.credentials,
            now: OffsetDateTime::now_utc(),
        })?;
        let mut request = self.client.request(method.clone(), url);
        for (name, value) in signed.headers {
            if name != "host" {
                request = request.header(name, value.trim_matches([' ', '\t', '\r', '\n']));
            }
        }
        if let Some(body) = init.body {
            request = request.body(body);
        }
        let response = request.send().await.map_err(|_| unreachable_store())?;
        let status = response.status().as_u16();
        if init.expect.contains(&status) {
            return Ok(response);
        }
        let text = response_text(response).await.unwrap_or_default();
        if status == 404 && method == Method::GET {
            return Err(CanopyError::named(
                ErrorCode::NotFound,
                "NotFoundError",
                "The file content is missing",
            ));
        }
        let code = xml_value(&text, "Code").map_or_else(String::new, |code| format!(" ({code})"));
        Err(unavailable(format!("The object store answered {status}{code}")))
    }
}

fn valid_virtual_bucket(bucket: &str) -> bool {
    let alphanumeric = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    (3..=63).contains(&bucket.len())
        && bucket.parse::<std::net::Ipv4Addr>().is_err()
        && bucket.split('.').all(|label| {
            let bytes = label.as_bytes();
            bytes.first().copied().is_some_and(alphanumeric)
                && bytes.last().copied().is_some_and(alphanumeric)
                && bytes.iter().copied().all(|byte| alphanumeric(byte) || byte == b'-')
        })
}

impl StorageBackend for S3Backend {
    fn max_multipart_parts(&self) -> Option<u64> {
        Some(10_000)
    }

    fn kind(&self) -> &str {
        self.options.kind.as_deref().unwrap_or("s3")
    }

    fn put<'a>(
        &'a self,
        key: &'a str,
        body: Vec<u8>,
        content_type: &'a str,
    ) -> BoxFuture<'a, Result<(), CanopyError>> {
        Box::pin(async move {
            self.request(
                Method::PUT,
                key,
                Request {
                    header: Some(("content-type", content_type)),
                    body: Some(body),
                    ..Request::default()
                },
            )
            .await?;
            Ok(())
        })
    }

    fn get<'a>(
        &'a self,
        key: &'a str,
        range: Option<ByteRange>,
    ) -> BoxFuture<'a, Result<ByteStream, CanopyError>> {
        Box::pin(async move {
            let range = range.map(|range| format!("bytes={}-{}", range.start, range.end));
            let response = self
                .request(
                    Method::GET,
                    key,
                    Request {
                        header: range.as_deref().map(|value| ("range", value)),
                        expect: &[200, 206],
                        ..Request::default()
                    },
                )
                .await?;
            let chunks = stream::unfold(Some(response), |response| async move {
                let mut response = response?;
                match response.chunk().await {
                    Ok(Some(chunk)) => Some((Ok(chunk.to_vec()), Some(response))),
                    Ok(None) => None,
                    Err(_) => Some((Err(unreachable_store()), None)),
                }
            });
            Ok(Box::pin(chunks) as ByteStream)
        })
    }

    fn delete<'a>(&'a self, key: &'a str) -> BoxFuture<'a, Result<(), CanopyError>> {
        Box::pin(async move {
            self.request(Method::DELETE, key, Request { expect: &[200, 204, 404], ..Request::default() })
                .await?;
            Ok(())
        })
    }

    fn create_multipart<'a>(
        &'a self,
        key: &'a str,
        content_type: &'a str,
    ) -> BoxFuture<'a, Result<String, CanopyError>> {
        Box::pin(async move {
            let response = self
                .request(
                    Method::POST,
                    key,
                    Request {
                        query: &[("uploads", "")],
                        header: Some(("content-type", content_type)),
                        ..Request::default()
                    },
                )
                .await?;
            xml_value(&response_text(response).await?, "UploadId")
                .map(str::to_owned)
                .ok_or_else(|| unavailable("The object store did not start the upload"))
        })
    }

    fn put_part<'a>(
        &'a self,
        key: &'a str,
        upload_id: &'a str,
        part: u32,
        body: Vec<u8>,
    ) -> BoxFuture<'a, Result<String, CanopyError>> {
        Box::pin(async move {
            let response = self
                .request(
                    Method::PUT,
                    key,
                    Request {
                        query: &[("partNumber", &part.to_string()), ("uploadId", upload_id)],
                        body: Some(body),
                        ..Request::default()
                    },
                )
                .await?;
            let etags = response.headers().get_all("etag");
            let mut values = etags.iter().peekable();
            if values.peek().is_none() {
                return Err(unavailable("The object store did not return an ETag"));
            }
            Ok(values
                .map(|value| value.as_bytes().iter().copied().map(char::from).collect::<String>())
                .collect::<Vec<_>>()
                .join(", "))
        })
    }

    fn complete_multipart<'a>(
        &'a self,
        key: &'a str,
        upload_id: &'a str,
        parts: &'a [UploadedPart],
    ) -> BoxFuture<'a, Result<(), CanopyError>> {
        Box::pin(async move {
            let mut parts: Vec<_> = parts.iter().collect();
            parts.sort_by_key(|part| part.part);
            let mut xml = String::from("<CompleteMultipartUpload>");
            for part in parts {
                let _ = write!(
                    xml,
                    "<Part><PartNumber>{}</PartNumber><ETag>{}</ETag></Part>",
                    part.part,
                    xml_escape(&part.etag)
                );
            }
            xml.push_str("</CompleteMultipartUpload>");
            let response = self
                .request(
                    Method::POST,
                    key,
                    Request {
                        query: &[("uploadId", upload_id)],
                        header: Some(("content-type", "application/xml")),
                        body: Some(xml.into_bytes()),
                        ..Request::default()
                    },
                )
                .await?;
            let text = response_text(response).await?;
            if text.contains("<Error>") {
                let code = xml_value(&text, "Code").unwrap_or("unknown");
                return Err(unavailable(format!("The object store could not join the parts ({code})")));
            }
            Ok(())
        })
    }

    fn abort_multipart<'a>(
        &'a self,
        key: &'a str,
        upload_id: &'a str,
    ) -> BoxFuture<'a, Result<(), CanopyError>> {
        Box::pin(async move {
            self.request(
                Method::DELETE,
                key,
                Request { query: &[("uploadId", upload_id)], expect: &[200, 204, 404], ..Request::default() },
            )
            .await?;
            Ok(())
        })
    }
}
