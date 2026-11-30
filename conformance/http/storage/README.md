# HTTP storage conformance

The storage fixtures capture the TypeScript handler's HTTP responses and MongoDB documents.
The Rust handler and the TypeScript replay compare their results against those fixtures.

Both handlers ignore `Range` on `HEAD` as required by [RFC 9110 section 14.2](https://www.rfc-editor.org/rfc/rfc9110.html#section-14.2).
For the second step of `ranges.head-range`, the replays expect status 200, a full content length of
10 and no `Content-Range`. They also check the empty body and the other recorded headers,
including `Accept-Ranges: bytes`. The fixture preserves the original TypeScript response.
