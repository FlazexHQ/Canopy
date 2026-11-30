export function loopbackUrl(target: string | URL): URL {
  const url = new URL(target)
  if (
    url.protocol !== "http:" ||
    url.hostname !== "127.0.0.1" ||
    url.port === "" ||
    url.username !== "" ||
    url.password !== ""
  )
    throw new Error("Expected a test server on IPv4 loopback")
  return url
}

export function fetchLoopback(target: string | URL, init: RequestInit): Promise<Response> {
  return fetch(loopbackUrl(target), { ...init, redirect: "error" })
}
