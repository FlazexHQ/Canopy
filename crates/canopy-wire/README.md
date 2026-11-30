# Canopy MongoDB wire endpoint

## API key authentication

For SCRAM-SHA-256, use the secret API key's returned `info.id` as the MongoDB username,
the full secret key as the password, and `authSource=admin`. The connection has the same
service role and key ID as a Data API request using that key. Publishable keys grant public
access and are ineligible for service authentication. Configured secret keys still use
the username `service`.

The daemon requires TLS for OIDC bearer authentication on listeners bound to network interfaces.
Loopback listeners also support OIDC for local development.

The control plane stores the salt, iteration count, StoredKey and ServerKey alongside
the API key hash in the meta database. The data plane checks the primary for an active
verifier during each handshake. Revoked or deleted keys cannot open new authenticated
connections.

Secret keys issued before SCRAM was available continue to work with the Data API.
To enable wire access for one, create a replacement secret key with
`POST /admin/v1/api-keys`, switch clients to its new ID and password, then revoke the
old key with `DELETE /admin/v1/api-keys/:id`.

## Wire compression

The endpoint negotiates `snappy`, `zlib` and `zstd` on `hello` or `isMaster`. The response lists
the supported compressors in the client's order. A hello with no offer retains the connection's
list. An offer with no supported compressors clears the list and the response omits the field.
A compressed request receives a reply using the same compressor. Handshake and authentication commands
always use uncompressed frames.

The endpoint closes the connection on a malformed compressed frame, an unnegotiated compressor, a
compressed handshake or authentication command, or a decompressed size mismatch. The configured
`maxMessageBytes` applies to both the compressed frame and the reconstructed message, including its
header. The Zstandard decoding window is also bounded by that limit.

The wire endpoint uses `snap` for raw Snappy, `flate2` with its Rust backend for zlib, and `ruzstd`
for Zstandard. These codecs implement the MongoDB formats without native compression libraries.

## Reads

`getMore` and `killCursors` accept a cursor from another connection on the same listener
when the authenticated principal, roles and verified claims match the original authorization
context. `getMore` requires the same logical session, including the absence of a session ID
for a cursor opened without one. Drivers may omit `lsid` on `killCursors`. When supplied, it
must match the cursor's logical session. The listener shares its cursor budget across connections.
Embedded listeners can share a `CursorStore` with `Session::with_shared_read_path`.

## Writes

Configure both `Session::with_read_path` and `Session::with_write_path` for the same application database and policy source. The read path resolves the authenticated principal's policy context. The write path applies its grants, document policies, field rules and limits. Each write statement runs in a majority acknowledged transaction. For ordered batches the first write error stops execution. Unordered batches continue, and earlier successful statements in either batch stay committed.

Retryable writes use the client session UUID, transaction number and statement ID to replay committed outcomes for the original caller within the mutation history TTL. A retry returns the original counts and upserted IDs. For `findAndModify`, it also returns the original projected image when the policy version and caller authorization context still match and the read grant does not depend on the clock. A positive `maxTimeMS` limits work before commit and stops the batch once the deadline expires. Commit recovery can continue after the deadline. Client transactions receive IllegalOperation (20) without retry labels.

The endpoint accepts the default write concern, `w: 1`, or `w: "majority"`, and always commits with majority write concern. It refuses `w: 0`, custom journaling and nonzero write concern timeouts. A fire and forget OP_MSG receives no reply and performs no write. The Data API also refuses pipeline updates, and the wire endpoint refuses `arrayFilters` and custom `collation`. Use a regular filter and update document. Unsupported command options receive BadValue (2).

Policy denials map to Unauthorized (13) without retry labels. DuplicateKey (11000) uses the Data API's sanitized error message. The write path discards raw duplicate key details. DocumentValidationFailure (121) reports collection validator failures. Canopy conflicts are not advertised as retryable WriteConflict errors.

For `findAndModify`, filters and sort may reference readable fields. The requested projection is applied to the policy filtered preimage or postimage inside the same transaction. A document the caller cannot read produces a null image.

## Change streams

When an update needs a document lookup, the watch reports the document as read after the batch,
like MongoDB's `fullDocument: "updateLookup"`. Several updates to the same document can carry
the same image. Canopy applies the caller's read policy and field rules to that image. If the
image no longer matches the policy for a document visible to the watch, Canopy emits a delete.
The update description compares consecutive visible images and reports changes to top level fields.
If Canopy loses continuity, the cursor ends with ChangeStreamHistoryLost (286).
