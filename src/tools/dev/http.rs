use std::fmt::Write as _;

use anyhow::Result;
use regex::Regex;
use serde_json::{Value, json};

use super::{extension_for, invalid};
use crate::output::Output;
use crate::registry::{Category, Tool, alias, example};
use crate::spec::{Args, short, text};
use crate::{aliases, examples, params};

pub fn tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "http-status",
            Category::Developer,
            "Look up HTTP status codes by number, class (4xx) or keyword, or list them all",
            params![short("query", "Code (404), class (5xx) or keyword (redirect, rate limit); leave out to list all").len(1, 100).optional().pos()],
            http_status,
        )
        .examples(examples![
            example("Look up a code", r##"{"query":"418"}"##).expect("418 I'm a teapot"),
            example("Search by keyword", r##"{"query":"rate limit"}"##).expect("429 Too Many Requests"),
            example("Every redirect", r##"{"query":"3xx"}"##).expect("\"count\":8"),
        ])
        .aliases(aliases![
            alias("http-status-codes", "Every HTTP status code explained"),
            alias("status-code-lookup", "What an HTTP status code means"),
        ]),
        Tool::new(
            "http-headers",
            Category::Developer,
            "Reference for common HTTP request, response and security headers with examples",
            params![short("query", "Header name or keyword (cache, cors, security); leave out to list all").len(1, 100).optional().pos()],
            http_headers,
        )
        .examples(examples![
            example("One header", r##"{"query":"content-security-policy"}"##).expect("Content-Security-Policy (response)"),
            example("CORS headers", r##"{"query":"cors"}"##).expect("Access-Control-Allow-Origin"),
        ])
        .aliases(aliases![
            alias("http-headers-reference", "HTTP header reference"),
            alias("http-header-lookup", "What an HTTP header does"),
        ]),
        Tool::new(
            "mime-lookup",
            Category::Developer,
            "Find the MIME type for a file extension or name, or the extensions for a MIME type",
            params![short("query", "Extension (png, .tar.gz), file name (photo.JPG) or MIME type (image/webp, image/*)").len(1, 255).pos()],
            mime_lookup,
        )
        .examples(examples![
            example("From a file name", r##"{"query":"photo.JPG"}"##).expect("MIME type: image/jpeg"),
            example("Extensions for a MIME type", r##"{"query":"image/webp"}"##).expect("Preferred extension: .webp"),
            example("Compound extension", r##"{"query":"archive.tar.gz"}"##).expect("application/gzip"),
        ])
        .aliases(aliases![
            alias("mime-type-lookup", "MIME type and extension lookup"),
            alias("mime-types", "File extension to MIME type"),
        ]),
        Tool::new(
            "user-agent",
            Category::Developer,
            "Parse a User-Agent string into browser, engine, operating system and device",
            params![text("user_agent", "The User-Agent header value").pos().len(1, 4096).no_file()],
            user_agent,
        )
        .examples(examples![
            example("iPhone Safari", r##"{"user_agent":"Mozilla/5.0 (iPhone; CPU iPhone OS 17_4 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.4 Mobile/15E148 Safari/604.1"}"##).expect("OS:      iOS 17.4"),
            example("Edge on Windows", r##"{"user_agent":"Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36 Edg/124.0.2478.51"}"##).expect("Browser: Edge 124.0.2478.51"),
            example("Search crawler", r##"{"user_agent":"Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)"}"##).expect("Browser: Googlebot 2.1"),
        ])
        .aliases(aliases![
            alias("user-agent-parser", "Parse user agent strings"),
            alias("ua-parser", "Read browser and OS from a user agent"),
        ]),
    ]
}

struct Status {
    code: u16,
    phrase: &'static str,
    description: &'static str,
    standard: bool,
}

const fn status(code: u16, phrase: &'static str, description: &'static str) -> Status {
    Status {
        code,
        phrase,
        description,
        standard: true,
    }
}

const fn unofficial(code: u16, phrase: &'static str, description: &'static str) -> Status {
    Status {
        code,
        phrase,
        description,
        standard: false,
    }
}

const STATUSES: &[Status] = &[
    status(
        100,
        "Continue",
        "The headers were received; the client should send the request body.",
    ),
    status(
        101,
        "Switching Protocols",
        "The server is switching to the protocol the client asked for with Upgrade, such as WebSocket.",
    ),
    status(
        102,
        "Processing",
        "WebDAV: the request was received and is still being processed.",
    ),
    status(
        103,
        "Early Hints",
        "Preliminary headers, usually Link preload hints, sent before the final response.",
    ),
    status(200, "OK", "The request succeeded."),
    status(
        201,
        "Created",
        "The request succeeded and a new resource was created, usually named by Location.",
    ),
    status(
        202,
        "Accepted",
        "The request was accepted for processing, which has not finished yet.",
    ),
    status(
        203,
        "Non-Authoritative Information",
        "Success, but the payload was modified by a transforming proxy.",
    ),
    status(204, "No Content", "Success with no response body."),
    status(
        205,
        "Reset Content",
        "Success; the client should reset the document view, such as a form.",
    ),
    status(
        206,
        "Partial Content",
        "Only part of the resource is returned, in answer to a Range request.",
    ),
    status(
        207,
        "Multi-Status",
        "WebDAV: the body holds status for several independent operations.",
    ),
    status(
        208,
        "Already Reported",
        "WebDAV: members of a binding were already listed earlier in the response.",
    ),
    status(
        226,
        "IM Used",
        "The response is the result of instance manipulations applied to the resource.",
    ),
    status(
        300,
        "Multiple Choices",
        "There are several representations to choose from.",
    ),
    status(
        301,
        "Moved Permanently",
        "The resource has a new permanent URL; clients may change POST to GET when following it.",
    ),
    status(
        302,
        "Found",
        "Temporary redirect; clients may change POST to GET when following it.",
    ),
    status(
        303,
        "See Other",
        "Fetch the result from another URL with GET, often after a form POST.",
    ),
    status(
        304,
        "Not Modified",
        "The cached copy is still valid (conditional GET with If-None-Match or If-Modified-Since).",
    ),
    status(
        305,
        "Use Proxy",
        "Deprecated: the resource must be accessed through a proxy.",
    ),
    status(
        307,
        "Temporary Redirect",
        "Temporary redirect that keeps the method and body.",
    ),
    status(
        308,
        "Permanent Redirect",
        "Permanent redirect that keeps the method and body.",
    ),
    status(
        400,
        "Bad Request",
        "The request is malformed, such as invalid syntax or framing.",
    ),
    status(
        401,
        "Unauthorized",
        "Authentication is required or failed; the response carries WWW-Authenticate.",
    ),
    status(
        402,
        "Payment Required",
        "Reserved for payment flows; some APIs use it for billing limits.",
    ),
    status(
        403,
        "Forbidden",
        "The server understood the request but refuses it; authenticating will not help.",
    ),
    status(404, "Not Found", "No resource exists at this URL."),
    status(
        405,
        "Method Not Allowed",
        "The method is not supported for this resource; see the Allow header.",
    ),
    status(
        406,
        "Not Acceptable",
        "No representation matches the Accept headers.",
    ),
    status(
        407,
        "Proxy Authentication Required",
        "The client must authenticate with the proxy.",
    ),
    status(
        408,
        "Request Timeout",
        "The server timed out waiting for the request.",
    ),
    status(
        409,
        "Conflict",
        "The request conflicts with the current state, such as an edit conflict.",
    ),
    status(
        410,
        "Gone",
        "The resource was removed permanently and will not come back.",
    ),
    status(
        411,
        "Length Required",
        "The request needs a Content-Length header.",
    ),
    status(
        412,
        "Precondition Failed",
        "A conditional header such as If-Match did not hold.",
    ),
    status(
        413,
        "Content Too Large",
        "The request body is larger than the server allows.",
    ),
    status(
        414,
        "URI Too Long",
        "The request URL is longer than the server will handle.",
    ),
    status(
        415,
        "Unsupported Media Type",
        "The request body's Content-Type is not supported.",
    ),
    status(
        416,
        "Range Not Satisfiable",
        "The requested Range lies outside the resource.",
    ),
    status(
        417,
        "Expectation Failed",
        "The Expect header could not be met.",
    ),
    status(
        418,
        "I'm a teapot",
        "April Fools RFC 2324; the server refuses to brew coffee in a teapot.",
    ),
    status(
        421,
        "Misdirected Request",
        "The request reached a server that cannot answer for this origin.",
    ),
    status(
        422,
        "Unprocessable Content",
        "The syntax is fine but the content fails validation.",
    ),
    status(423, "Locked", "WebDAV: the resource is locked."),
    status(
        424,
        "Failed Dependency",
        "WebDAV: the request failed because an earlier one failed.",
    ),
    status(
        425,
        "Too Early",
        "The server will not process a request that might be replayed (TLS early data).",
    ),
    status(
        426,
        "Upgrade Required",
        "The client must switch to another protocol given in Upgrade.",
    ),
    status(
        428,
        "Precondition Required",
        "The request must be conditional, to avoid lost updates.",
    ),
    status(
        429,
        "Too Many Requests",
        "Rate limited; Retry-After may say when to try again.",
    ),
    status(
        431,
        "Request Header Fields Too Large",
        "The headers, or one header, are too large.",
    ),
    status(
        451,
        "Unavailable For Legal Reasons",
        "Blocked for legal reasons, such as a court order.",
    ),
    status(
        500,
        "Internal Server Error",
        "The server hit an unexpected condition.",
    ),
    status(
        501,
        "Not Implemented",
        "The server does not support the functionality required.",
    ),
    status(
        502,
        "Bad Gateway",
        "A gateway or proxy got an invalid response from the upstream server.",
    ),
    status(
        503,
        "Service Unavailable",
        "The server is overloaded or down for maintenance; Retry-After may be set.",
    ),
    status(
        504,
        "Gateway Timeout",
        "A gateway or proxy did not get a timely response from upstream.",
    ),
    status(
        505,
        "HTTP Version Not Supported",
        "The HTTP version of the request is not supported.",
    ),
    status(
        506,
        "Variant Also Negotiates",
        "Content negotiation is misconfigured into a loop.",
    ),
    status(
        507,
        "Insufficient Storage",
        "WebDAV: the server cannot store what is needed to finish.",
    ),
    status(
        508,
        "Loop Detected",
        "WebDAV: an infinite loop was found while processing.",
    ),
    status(
        510,
        "Not Extended",
        "Further extensions are required to fulfil the request.",
    ),
    status(
        511,
        "Network Authentication Required",
        "Log in to the network first, as with captive portals.",
    ),
    unofficial(419, "Page Expired", "Laravel: the CSRF token expired."),
    unofficial(
        420,
        "Enhance Your Calm",
        "Old Twitter API rate limit response.",
    ),
    unofficial(
        444,
        "No Response",
        "nginx: closed the connection without sending anything.",
    ),
    unofficial(
        494,
        "Request Header Too Large",
        "nginx: the request header is too large.",
    ),
    unofficial(
        495,
        "SSL Certificate Error",
        "nginx: the client certificate is invalid.",
    ),
    unofficial(
        496,
        "SSL Certificate Required",
        "nginx: a client certificate is required but missing.",
    ),
    unofficial(
        497,
        "HTTP Request Sent to HTTPS Port",
        "nginx: plain HTTP was sent to an HTTPS port.",
    ),
    unofficial(
        499,
        "Client Closed Request",
        "nginx: the client closed the connection before the response.",
    ),
    unofficial(
        520,
        "Web Server Returned an Unknown Error",
        "Cloudflare: the origin returned an empty or unexpected response.",
    ),
    unofficial(
        521,
        "Web Server Is Down",
        "Cloudflare: the origin refused the connection.",
    ),
    unofficial(
        522,
        "Connection Timed Out",
        "Cloudflare: the TCP connection to the origin timed out.",
    ),
    unofficial(
        523,
        "Origin Is Unreachable",
        "Cloudflare: the origin could not be reached.",
    ),
    unofficial(
        524,
        "A Timeout Occurred",
        "Cloudflare: the origin accepted the connection but did not answer in time.",
    ),
    unofficial(
        525,
        "SSL Handshake Failed",
        "Cloudflare: the TLS handshake with the origin failed.",
    ),
    unofficial(
        526,
        "Invalid SSL Certificate",
        "Cloudflare: the origin certificate could not be validated.",
    ),
];

fn class_name(code: u16) -> &'static str {
    match code / 100 {
        1 => "Informational",
        2 => "Success",
        3 => "Redirection",
        4 => "Client error",
        _ => "Server error",
    }
}

fn status_json(entry: &Status) -> Value {
    json!({
        "code": entry.code,
        "phrase": entry.phrase,
        "class": class_name(entry.code),
        "description": entry.description,
        "standard": entry.standard,
    })
}

fn http_status(args: &Args) -> Result<Output> {
    let query = args.opt_str("query").map(|q| q.trim().to_lowercase());
    let mut found: Vec<&Status> = match query.as_deref() {
        None => STATUSES.iter().collect(),
        Some(q) if q.len() == 3 && q.ends_with("xx") => {
            let class = q.chars().next().and_then(|c| c.to_digit(10)).unwrap_or(0) as u16;
            STATUSES
                .iter()
                .filter(|entry| entry.code / 100 == class)
                .collect()
        }
        Some(q) if q.parse::<u16>().is_ok() => STATUSES
            .iter()
            .filter(|entry| entry.code.to_string() == q)
            .collect(),
        Some(q) => {
            let words: Vec<&str> = q.split_whitespace().collect();
            STATUSES
                .iter()
                .filter(|entry| {
                    let haystack = format!("{} {} {}", entry.code, entry.phrase, entry.description)
                        .to_lowercase();
                    words.iter().all(|word| haystack.contains(word))
                })
                .collect()
        }
    };
    found.sort_by_key(|entry| entry.code);
    if found.is_empty() {
        return Err(invalid(format!(
            "no HTTP status matches `{}`",
            query.unwrap_or_default()
        )));
    }
    let mut text = String::new();
    for entry in &found {
        let flag = if entry.standard { "" } else { " (unofficial)" };
        let _ = writeln!(
            text,
            "{} {}{flag}\n    {}",
            entry.code, entry.phrase, entry.description
        );
    }
    let items: Vec<Value> = found.iter().map(|entry| status_json(entry)).collect();
    Ok(Output::with(
        text,
        json!({ "count": items.len(), "statuses": items }),
    ))
}

struct Header {
    name: &'static str,
    kind: &'static str,
    description: &'static str,
    example: &'static str,
}

const fn header(
    name: &'static str,
    kind: &'static str,
    description: &'static str,
    example: &'static str,
) -> Header {
    Header {
        name,
        kind,
        description,
        example,
    }
}

const HEADERS: &[Header] = &[
    header(
        "Accept",
        "request",
        "Media types the client can handle, with optional q weights.",
        "Accept: text/html,application/json;q=0.9,*/*;q=0.8",
    ),
    header(
        "Accept-Encoding",
        "request",
        "Compression the client understands.",
        "Accept-Encoding: gzip, deflate, br, zstd",
    ),
    header(
        "Accept-Language",
        "request",
        "Preferred natural languages.",
        "Accept-Language: en-US,en;q=0.9,de;q=0.7",
    ),
    header(
        "Accept-Ranges",
        "response",
        "Whether the server supports range requests.",
        "Accept-Ranges: bytes",
    ),
    header(
        "Access-Control-Allow-Credentials",
        "response",
        "CORS: whether the response may be shared when credentials are included.",
        "Access-Control-Allow-Credentials: true",
    ),
    header(
        "Access-Control-Allow-Headers",
        "response",
        "CORS: request headers allowed in the actual request (preflight answer).",
        "Access-Control-Allow-Headers: Content-Type, Authorization",
    ),
    header(
        "Access-Control-Allow-Methods",
        "response",
        "CORS: methods allowed for the resource (preflight answer).",
        "Access-Control-Allow-Methods: GET, POST, PUT, DELETE",
    ),
    header(
        "Access-Control-Allow-Origin",
        "response",
        "CORS: which origin may read the response.",
        "Access-Control-Allow-Origin: https://app.example.com",
    ),
    header(
        "Access-Control-Expose-Headers",
        "response",
        "CORS: response headers scripts may read.",
        "Access-Control-Expose-Headers: X-Request-Id",
    ),
    header(
        "Access-Control-Max-Age",
        "response",
        "CORS: seconds a preflight result may be cached.",
        "Access-Control-Max-Age: 86400",
    ),
    header(
        "Access-Control-Request-Headers",
        "request",
        "CORS preflight: headers the actual request will send.",
        "Access-Control-Request-Headers: content-type",
    ),
    header(
        "Access-Control-Request-Method",
        "request",
        "CORS preflight: method the actual request will use.",
        "Access-Control-Request-Method: PUT",
    ),
    header(
        "Age",
        "response",
        "Seconds the response has been in a shared cache.",
        "Age: 120",
    ),
    header(
        "Allow",
        "response",
        "Methods the resource supports, sent with 405.",
        "Allow: GET, HEAD, POST",
    ),
    header(
        "Alt-Svc",
        "response",
        "Alternative services, such as HTTP/3 on another port.",
        "Alt-Svc: h3=\":443\"; ma=86400",
    ),
    header(
        "Authorization",
        "request",
        "Credentials for the server, such as a Bearer token or Basic auth.",
        "Authorization: Bearer eyJhbGciOi...",
    ),
    header(
        "Cache-Control",
        "both",
        "Caching rules: max-age, no-cache, no-store, private, public, immutable, s-maxage.",
        "Cache-Control: public, max-age=31536000, immutable",
    ),
    header(
        "Clear-Site-Data",
        "response",
        "Ask the browser to clear cookies, storage or cache for the site.",
        "Clear-Site-Data: \"cache\", \"cookies\", \"storage\"",
    ),
    header(
        "Connection",
        "both",
        "Connection options such as keep-alive or close (not allowed in HTTP/2).",
        "Connection: keep-alive",
    ),
    header(
        "Content-Disposition",
        "response",
        "Show inline or download as an attachment with a file name.",
        "Content-Disposition: attachment; filename=\"report.pdf\"",
    ),
    header(
        "Content-Encoding",
        "both",
        "Compression applied to the body.",
        "Content-Encoding: gzip",
    ),
    header(
        "Content-Language",
        "both",
        "Language of the content.",
        "Content-Language: en-GB",
    ),
    header(
        "Content-Length",
        "both",
        "Body size in bytes.",
        "Content-Length: 348",
    ),
    header(
        "Content-Location",
        "response",
        "Direct URL of the returned representation.",
        "Content-Location: /docs/index.en.html",
    ),
    header(
        "Content-Range",
        "response",
        "Which part of the resource a 206 response holds.",
        "Content-Range: bytes 0-1023/146515",
    ),
    header(
        "Content-Security-Policy",
        "response",
        "Security: allowed sources for scripts, styles, images, frames and more.",
        "Content-Security-Policy: default-src 'self'; img-src 'self' https:",
    ),
    header(
        "Content-Security-Policy-Report-Only",
        "response",
        "Security: test a CSP and report violations without blocking.",
        "Content-Security-Policy-Report-Only: default-src 'self'; report-to csp",
    ),
    header(
        "Content-Type",
        "both",
        "Media type and charset of the body.",
        "Content-Type: application/json; charset=utf-8",
    ),
    header(
        "Cookie",
        "request",
        "Cookies previously set by the server.",
        "Cookie: session=abc123; theme=dark",
    ),
    header(
        "Cross-Origin-Embedder-Policy",
        "response",
        "Security: require CORP or CORS for embedded resources (cross-origin isolation).",
        "Cross-Origin-Embedder-Policy: require-corp",
    ),
    header(
        "Cross-Origin-Opener-Policy",
        "response",
        "Security: isolate the browsing context from cross-origin windows.",
        "Cross-Origin-Opener-Policy: same-origin",
    ),
    header(
        "Cross-Origin-Resource-Policy",
        "response",
        "Security: who may load this resource.",
        "Cross-Origin-Resource-Policy: same-site",
    ),
    header(
        "Date",
        "both",
        "When the message was sent.",
        "Date: Wed, 21 Oct 2025 07:28:00 GMT",
    ),
    header(
        "ETag",
        "response",
        "Identifier of a specific version of the resource, for caching and conditional requests.",
        "ETag: \"33a64df551425fcc55e4d42a148795d9f25f89d4\"",
    ),
    header(
        "Expect",
        "request",
        "Expectations the server must meet, such as 100-continue.",
        "Expect: 100-continue",
    ),
    header(
        "Expires",
        "response",
        "Date after which the response is stale (Cache-Control max-age wins).",
        "Expires: Wed, 21 Oct 2025 07:28:00 GMT",
    ),
    header(
        "Forwarded",
        "request",
        "Standard form of client and proxy details added by proxies.",
        "Forwarded: for=192.0.2.60;proto=https;by=203.0.113.43",
    ),
    header(
        "Host",
        "request",
        "Host and port the request is for (required in HTTP/1.1).",
        "Host: api.example.com",
    ),
    header(
        "If-Match",
        "request",
        "Only act if the ETag matches; prevents lost updates.",
        "If-Match: \"xyzzy\"",
    ),
    header(
        "If-Modified-Since",
        "request",
        "Return 304 unless changed since this date.",
        "If-Modified-Since: Wed, 21 Oct 2025 07:28:00 GMT",
    ),
    header(
        "If-None-Match",
        "request",
        "Return 304 if the ETag still matches.",
        "If-None-Match: \"33a64df5\"",
    ),
    header(
        "If-Range",
        "request",
        "Send the range only if the resource is unchanged.",
        "If-Range: \"33a64df5\"",
    ),
    header(
        "If-Unmodified-Since",
        "request",
        "Only act if not modified since this date.",
        "If-Unmodified-Since: Wed, 21 Oct 2025 07:28:00 GMT",
    ),
    header(
        "Keep-Alive",
        "both",
        "Timeout and maximum requests for a persistent connection.",
        "Keep-Alive: timeout=5, max=1000",
    ),
    header(
        "Last-Modified",
        "response",
        "When the resource last changed.",
        "Last-Modified: Wed, 21 Oct 2025 07:28:00 GMT",
    ),
    header(
        "Link",
        "response",
        "Related resources, such as preload hints or pagination.",
        "Link: </style.css>; rel=preload; as=style",
    ),
    header(
        "Location",
        "response",
        "Redirect target, or the URL of a newly created resource.",
        "Location: /users/42",
    ),
    header(
        "Origin",
        "request",
        "Origin that started the request (used by CORS and CSRF checks).",
        "Origin: https://app.example.com",
    ),
    header(
        "Permissions-Policy",
        "response",
        "Security: allow or block browser features such as camera or geolocation.",
        "Permissions-Policy: camera=(), geolocation=(self)",
    ),
    header(
        "Pragma",
        "request",
        "HTTP/1.0 cache control; use Cache-Control instead.",
        "Pragma: no-cache",
    ),
    header(
        "Proxy-Authenticate",
        "response",
        "How to authenticate with a proxy (sent with 407).",
        "Proxy-Authenticate: Basic realm=\"proxy\"",
    ),
    header(
        "Proxy-Authorization",
        "request",
        "Credentials for a proxy.",
        "Proxy-Authorization: Basic dXNlcjpwYXNz",
    ),
    header(
        "Range",
        "request",
        "Ask for part of a resource.",
        "Range: bytes=0-1023",
    ),
    header(
        "Referer",
        "request",
        "Address of the page that linked to this request.",
        "Referer: https://example.com/page",
    ),
    header(
        "Referrer-Policy",
        "response",
        "Security: how much referrer information to send.",
        "Referrer-Policy: strict-origin-when-cross-origin",
    ),
    header(
        "Retry-After",
        "response",
        "When to retry after 429 or 503, in seconds or as a date.",
        "Retry-After: 120",
    ),
    header(
        "Sec-Fetch-Dest",
        "request",
        "Fetch metadata: where the response will be used.",
        "Sec-Fetch-Dest: document",
    ),
    header(
        "Sec-Fetch-Mode",
        "request",
        "Fetch metadata: the request mode (cors, navigate, no-cors).",
        "Sec-Fetch-Mode: cors",
    ),
    header(
        "Sec-Fetch-Site",
        "request",
        "Fetch metadata: relation between the initiator and target origin.",
        "Sec-Fetch-Site: same-origin",
    ),
    header(
        "Server",
        "response",
        "Software used by the origin server.",
        "Server: nginx/1.27.0",
    ),
    header(
        "Server-Timing",
        "response",
        "Server performance metrics shown in browser dev tools.",
        "Server-Timing: db;dur=53, app;dur=47.2",
    ),
    header(
        "Set-Cookie",
        "response",
        "Store a cookie, with Expires, Max-Age, Domain, Path, Secure, HttpOnly and SameSite.",
        "Set-Cookie: session=abc; Path=/; Secure; HttpOnly; SameSite=Lax",
    ),
    header(
        "Strict-Transport-Security",
        "response",
        "Security: HSTS, always use HTTPS for this host.",
        "Strict-Transport-Security: max-age=63072000; includeSubDomains; preload",
    ),
    header(
        "TE",
        "request",
        "Transfer encodings the client accepts, such as trailers.",
        "TE: trailers",
    ),
    header(
        "Trailer",
        "both",
        "Headers that will follow a chunked body.",
        "Trailer: Expires",
    ),
    header(
        "Transfer-Encoding",
        "both",
        "How the body is framed in HTTP/1.1, such as chunked.",
        "Transfer-Encoding: chunked",
    ),
    header(
        "Upgrade",
        "both",
        "Switch to another protocol, such as websocket.",
        "Upgrade: websocket",
    ),
    header(
        "Upgrade-Insecure-Requests",
        "request",
        "The client prefers an HTTPS version of the page.",
        "Upgrade-Insecure-Requests: 1",
    ),
    header(
        "User-Agent",
        "request",
        "Client software and platform.",
        "User-Agent: Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) ...",
    ),
    header(
        "Vary",
        "response",
        "Request headers that change the response, for caches.",
        "Vary: Accept-Encoding, Origin",
    ),
    header(
        "Via",
        "both",
        "Proxies the message passed through.",
        "Via: 1.1 varnish",
    ),
    header(
        "WWW-Authenticate",
        "response",
        "How to authenticate (sent with 401).",
        "WWW-Authenticate: Bearer realm=\"api\", error=\"invalid_token\"",
    ),
    header(
        "X-Content-Type-Options",
        "response",
        "Security: stop MIME sniffing.",
        "X-Content-Type-Options: nosniff",
    ),
    header(
        "X-Forwarded-For",
        "request",
        "Client IP chain added by proxies (de facto standard).",
        "X-Forwarded-For: 203.0.113.195, 70.41.3.18",
    ),
    header(
        "X-Forwarded-Host",
        "request",
        "Original Host requested by the client, added by proxies.",
        "X-Forwarded-Host: example.com",
    ),
    header(
        "X-Forwarded-Proto",
        "request",
        "Original protocol (http or https), added by proxies.",
        "X-Forwarded-Proto: https",
    ),
    header(
        "X-Frame-Options",
        "response",
        "Security: whether the page may be framed (CSP frame-ancestors supersedes it).",
        "X-Frame-Options: DENY",
    ),
    header(
        "X-Request-Id",
        "both",
        "Correlation ID to trace a request across services.",
        "X-Request-Id: 2f1c8e4a-7b9d-4c1e-a3f5-6d8b9e0c1a2b",
    ),
];

fn header_json(entry: &Header) -> Value {
    json!({ "name": entry.name, "kind": entry.kind, "description": entry.description, "example": entry.example })
}

fn http_headers(args: &Args) -> Result<Output> {
    let query = args.opt_str("query").map(|q| q.trim().to_lowercase());
    let found: Vec<&Header> = match query.as_deref() {
        None => HEADERS.iter().collect(),
        Some(q) => {
            let exact: Vec<&Header> = HEADERS
                .iter()
                .filter(|entry| entry.name.to_lowercase() == q)
                .collect();
            if exact.is_empty() {
                let words: Vec<&str> = q.split_whitespace().collect();
                HEADERS
                    .iter()
                    .filter(|entry| {
                        let haystack =
                            format!("{} {} {}", entry.name, entry.kind, entry.description)
                                .to_lowercase();
                        words.iter().all(|word| haystack.contains(word))
                    })
                    .collect()
            } else {
                exact
            }
        }
    };
    if found.is_empty() {
        return Err(invalid(format!(
            "no header matches `{}`",
            query.unwrap_or_default()
        )));
    }
    let mut text = String::new();
    for entry in &found {
        let _ = writeln!(
            text,
            "{} ({})\n    {}\n    {}",
            entry.name, entry.kind, entry.description, entry.example
        );
    }
    let items: Vec<Value> = found.iter().map(|entry| header_json(entry)).collect();
    Ok(Output::with(
        text,
        json!({ "count": items.len(), "headers": items }),
    ))
}

fn mime_lookup(args: &Args) -> Result<Output> {
    let query = args.str("query")?.trim().to_lowercase();
    if let Some((top, sub)) = query.split_once('/').filter(|_| !query.starts_with('.')) {
        let extensions: Vec<&str> = mime_guess::get_extensions(top, sub)
            .map(<[&str]>::to_vec)
            .unwrap_or_default();
        if extensions.is_empty() {
            return Err(invalid(format!("no known extensions for `{query}`")));
        }
        let preferred = if sub == "*" {
            None
        } else {
            Some(extension_for(&[], Some(&query)))
        };
        let text = match &preferred {
            Some(ext) => format!(
                "{query}\nPreferred extension: .{ext}\nAll extensions: {}",
                extensions.join(", ")
            ),
            None => format!("{query}\nExtensions: {}", extensions.join(", ")),
        };
        return Ok(Output::with(
            text,
            json!({ "mime": query, "preferred_extension": preferred, "extensions": extensions }),
        ));
    }
    let name = query.trim_start_matches('.');
    let mut candidates = vec![name.to_owned()];
    let parts: Vec<&str> = name.split('.').collect();
    for start in 1..parts.len() {
        candidates.push(parts[start..].join("."));
    }
    for candidate in &candidates {
        let mimes: Vec<String> = mime_guess::from_ext(candidate)
            .iter()
            .map(|mime| mime.essence_str().to_owned())
            .collect();
        if let Some(primary) = mimes.first() {
            let text = format!(
                ".{candidate}\nMIME type: {primary}{}",
                if mimes.len() > 1 {
                    format!("\nAlso: {}", mimes[1..].join(", "))
                } else {
                    String::new()
                }
            );
            return Ok(Output::with(
                text,
                json!({ "extension": candidate, "mime": primary, "mimes": mimes }),
            ));
        }
    }
    Err(invalid(format!("no MIME type is known for `{query}`")))
}

fn capture(pattern: &str, text: &str) -> Option<String> {
    Regex::new(pattern)
        .ok()?
        .captures(text)?
        .get(1)
        .map(|m| m.as_str().to_owned())
}

fn engine(ua: &str) -> (Option<&'static str>, Option<String>) {
    if ua.contains("Trident/") {
        return (Some("Trident"), capture(r"Trident/([\d.]+)", ua));
    }
    if ua.contains("Edge/") {
        return (Some("EdgeHTML"), capture(r"Edge/([\d.]+)", ua));
    }
    if ua.contains("Presto/") {
        return (Some("Presto"), capture(r"Presto/([\d.]+)", ua));
    }
    if ua.contains("Gecko/") && ua.contains("rv:") && !ua.contains("like Gecko") {
        return (Some("Gecko"), capture(r"rv:([\d.]+)", ua));
    }
    if ua.contains("Chrome/") || ua.contains("Chromium/") {
        return (Some("Blink"), capture(r"(?:Chrome|Chromium)/([\d.]+)", ua));
    }
    if ua.contains("AppleWebKit/") {
        return (Some("WebKit"), capture(r"AppleWebKit/([\d.]+)", ua));
    }
    (None, None)
}

fn device(ua: &str, category: &str) -> (&'static str, Option<String>, Option<String>) {
    let lower = ua.to_lowercase();
    if category == "crawler"
        || [
            "bot",
            "spider",
            "crawl",
            "slurp",
            "curl/",
            "wget/",
            "python-requests",
            "httpie",
        ]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        return ("bot", None, None);
    }
    if lower.contains("ipad") || (lower.contains("macintosh") && lower.contains("mobile/")) {
        return ("tablet", Some("Apple".to_owned()), Some("iPad".to_owned()));
    }
    if lower.contains("iphone") {
        return (
            "mobile",
            Some("Apple".to_owned()),
            Some("iPhone".to_owned()),
        );
    }
    if lower.contains("ipod") {
        return (
            "mobile",
            Some("Apple".to_owned()),
            Some("iPod touch".to_owned()),
        );
    }
    if [
        "smart-tv", "smarttv", "googletv", "appletv", "hbbtv", "web0s", "tizen", "roku", "crkey",
        "bravia",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
    {
        return ("tv", None, None);
    }
    if ["playstation", "xbox", "nintendo"]
        .iter()
        .any(|needle| lower.contains(needle))
    {
        return ("console", None, None);
    }
    if lower.contains("android") {
        let model = capture(r";\s*([^;)]+?)(?:\s+Build/[^;)]*)?\)", ua).filter(|model| {
            !model.starts_with("Android")
                && model != "K"
                && !model.contains("Linux")
                && !model.is_empty()
        });
        let vendor = model.as_deref().and_then(|model| {
            let upper = model.to_uppercase();
            if upper.starts_with("SM-") || upper.starts_with("GT-") || upper.contains("SAMSUNG") {
                Some("Samsung")
            } else if upper.starts_with("PIXEL") || upper.starts_with("NEXUS") {
                Some("Google")
            } else if upper.contains("REDMI")
                || upper.starts_with("MI ")
                || upper.contains("XIAOMI")
                || upper.starts_with("POCO")
            {
                Some("Xiaomi")
            } else if upper.starts_with("ONEPLUS") || upper.starts_with("CPH") {
                Some("OnePlus/Oppo")
            } else if upper.contains("MOTO") || upper.starts_with("XT") {
                Some("Motorola")
            } else if upper.starts_with("HUAWEI") || upper.contains("-L") && upper.contains("HW") {
                Some("Huawei")
            } else {
                None
            }
        });
        let kind = if lower.contains("mobile") {
            "mobile"
        } else {
            "tablet"
        };
        return (kind, vendor.map(str::to_owned), model);
    }
    match category {
        "smartphone" | "mobilephone" => ("mobile", None, None),
        "appliance" => ("appliance", None, None),
        "pc" => ("desktop", None, None),
        _ => ("unknown", None, None),
    }
}

fn user_agent(args: &Args) -> Result<Output> {
    let ua = args.str("user_agent")?.trim();
    let parser = woothee::parser::Parser::new();
    let parsed = parser.parse(ua);
    let (name, version, os, os_version, category, vendor) = match &parsed {
        Some(result) => (
            result.name.to_owned(),
            result.version.to_owned(),
            result.os.to_owned(),
            result.os_version.to_string(),
            result.category.to_owned(),
            result.vendor.to_owned(),
        ),
        None => Default::default(),
    };
    let unknown = |value: String| {
        if value.is_empty() || value == "UNKNOWN" {
            None
        } else {
            Some(value)
        }
    };
    let mut browser = unknown(name);
    let mut browser_version = unknown(version);
    let checks: [(&str, &str); 12] = [
        ("Googlebot", r"Googlebot/([\d.]+)"),
        ("Bingbot", r"(?i)bingbot/([\d.]+)"),
        ("GPTBot", r"GPTBot/([\d.]+)"),
        ("Edge", r"(?:Edg|EdgA|EdgiOS)/([\d.]+)"),
        ("Opera", r"(?:OPR|OPiOS)/([\d.]+)"),
        ("Samsung Internet", r"SamsungBrowser/([\d.]+)"),
        ("Brave", r"Brave/([\d.]+)"),
        ("Vivaldi", r"Vivaldi/([\d.]+)"),
        ("Yandex Browser", r"YaBrowser/([\d.]+)"),
        ("Chrome", r"CriOS/([\d.]+)"),
        ("Firefox", r"FxiOS/([\d.]+)"),
        ("DuckDuckGo", r"Ddg/([\d.]+)"),
    ];
    for (label, pattern) in checks {
        if let Some(found) = capture(pattern, ua) {
            browser = Some(label.to_owned());
            browser_version = Some(found);
            break;
        }
    }
    if browser.is_none() || browser.as_deref() == Some("HTTP Library") {
        for (label, pattern) in [
            ("curl", r"curl/([\d.]+)"),
            ("Wget", r"Wget/([\d.]+)"),
            ("Python requests", r"python-requests/([\d.]+)"),
            ("HTTPie", r"HTTPie/([\d.]+)"),
            ("Postman", r"PostmanRuntime/([\d.]+)"),
            ("Go HTTP client", r"Go-http-client/([\d.]+)"),
            ("Node.js", r"node-fetch/([\d.]+)"),
        ] {
            if let Some(found) = capture(pattern, ua) {
                browser = Some(label.to_owned());
                browser_version = Some(found);
                break;
            }
        }
    }
    let mut os = unknown(os);
    let mut os_version = unknown(os_version);
    if ua.contains("Windows NT 10.0") {
        os = Some("Windows".to_owned());
        os_version = Some("10 or 11".to_owned());
    }
    if let Some(version) = capture(r"(?:iPhone|CPU) OS ([\d_]+)", ua) {
        os = Some(if ua.contains("iPad") {
            "iPadOS".to_owned()
        } else {
            "iOS".to_owned()
        });
        os_version = Some(version.replace('_', "."));
    } else if let Some(version) = capture(r"Mac OS X ([\d_.]+)", ua) {
        os = Some("macOS".to_owned());
        os_version = Some(version.replace('_', "."));
    } else if let Some(version) = capture(r"Android ([\d.]+)", ua) {
        os = Some("Android".to_owned());
        os_version = Some(version);
    } else if ua.contains("CrOS") {
        os = Some("ChromeOS".to_owned());
        os_version = capture(r"CrOS \S+ ([\d.]+)", ua);
    } else if os.is_none() && ua.contains("Linux") {
        os = Some("Linux".to_owned());
    }
    let (engine_name, engine_version) = engine(ua);
    let (device_type, device_vendor, model) = device(ua, &category);
    let mut notes = Vec::new();
    if ua.contains("Mac OS X 10_15_7") || ua.contains("Mac OS X 10.15") {
        notes.push("macOS version is frozen at 10.15.7 in modern browser user agents".to_owned());
    }
    if ua.contains("Windows NT 10.0") {
        notes.push("Windows 10 and 11 send the same NT 10.0 token".to_owned());
    }
    let data = json!({
        "user_agent": ua,
        "browser": { "name": browser, "version": browser_version, "major": browser_version.as_deref().and_then(|v| v.split('.').next()) },
        "engine": { "name": engine_name, "version": engine_version },
        "os": { "name": os, "version": os_version },
        "device": { "type": device_type, "vendor": device_vendor, "model": model },
        "is_bot": device_type == "bot",
        "is_mobile": matches!(device_type, "mobile" | "tablet"),
        "vendor": unknown(vendor),
        "notes": notes,
    });
    let show = |value: &Value| {
        value
            .as_str()
            .map_or_else(|| "unknown".to_owned(), str::to_owned)
    };
    let line = |label: &str, part: &Value| {
        format!(
            "{label}{} {}",
            show(&part["name"]),
            part["version"].as_str().unwrap_or_default()
        )
        .trim_end()
        .to_owned()
    };
    let mut text = format!(
        "{}\n{}\n{}\nDevice:  {}",
        line("Browser: ", &data["browser"]),
        line("Engine:  ", &data["engine"]),
        line("OS:      ", &data["os"]),
        device_type
    );
    if let Some(model) = data["device"]["model"].as_str() {
        let vendor = data["device"]["vendor"]
            .as_str()
            .map(|v| format!("{v} "))
            .unwrap_or_default();
        text.push_str(&format!(" ({vendor}{model})"));
    }
    for note in &notes {
        text.push_str(&format!("\nNote: {note}"));
    }
    Ok(Output::with(text, data))
}

#[cfg(test)]
mod tests {
    use serde_json::Map;

    use super::*;
    use crate::spec::validate;

    fn run(name: &str, args: Value) -> Result<Output> {
        let tool = tools().into_iter().find(|tool| tool.name == name).unwrap();
        let map: Map<String, Value> = args.as_object().cloned().unwrap();
        (tool.run)(&validate(tool.params, map)?)
    }

    #[test]
    fn looks_up_statuses() {
        let out = run("http-status", json!({ "query": "418" })).unwrap();
        assert_eq!(out.data["statuses"][0]["phrase"], "I'm a teapot");
        let out = run("http-status", json!({ "query": "3xx" })).unwrap();
        assert_eq!(out.data["count"], 8);
        let out = run("http-status", json!({ "query": "rate limit" })).unwrap();
        assert_eq!(out.data["statuses"][0]["code"], 420);
        assert!(run("http-status", json!({ "query": "999" })).is_err());
        let all = run("http-status", json!({})).unwrap();
        assert_eq!(all.data["count"], STATUSES.len());
    }

    #[test]
    fn looks_up_headers_and_mimes() {
        let out = run("http-headers", json!({ "query": "etag" })).unwrap();
        assert_eq!(out.data["count"], 1);
        let out = run("http-headers", json!({ "query": "security" })).unwrap();
        assert!(out.data["count"].as_u64().unwrap() >= 8);
        let out = run("mime-lookup", json!({ "query": "photo.JPG" })).unwrap();
        assert_eq!(out.data["mime"], "image/jpeg");
        let out = run("mime-lookup", json!({ "query": "image/jpeg" })).unwrap();
        assert_eq!(out.data["preferred_extension"], "jpg");
        let out = run("mime-lookup", json!({ "query": ".webp" })).unwrap();
        assert_eq!(out.data["mime"], "image/webp");
        let out = run("mime-lookup", json!({ "query": "archive.tar.gz" })).unwrap();
        assert_eq!(out.data["extension"], "gz");
        assert!(run("mime-lookup", json!({ "query": "zzqx" })).is_err());
    }

    #[test]
    fn parses_user_agents() {
        let chrome = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
        let out = run("user-agent", json!({ "user_agent": chrome })).unwrap();
        assert_eq!(out.data["browser"]["name"], "Chrome");
        assert_eq!(out.data["browser"]["major"], "131");
        assert_eq!(out.data["engine"]["name"], "Blink");
        assert_eq!(out.data["os"]["name"], "Windows");
        assert_eq!(out.data["device"]["type"], "desktop");
        let iphone = "Mozilla/5.0 (iPhone; CPU iPhone OS 17_5 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/17.5 Mobile/15E148 Safari/604.1";
        let out = run("user-agent", json!({ "user_agent": iphone })).unwrap();
        assert_eq!(out.data["browser"]["name"], "Safari");
        assert_eq!(out.data["os"]["name"], "iOS");
        assert_eq!(out.data["os"]["version"], "17.5");
        assert_eq!(out.data["engine"]["name"], "WebKit");
        assert_eq!(out.data["device"]["type"], "mobile");
        let firefox = "Mozilla/5.0 (X11; Linux x86_64; rv:133.0) Gecko/20100101 Firefox/133.0";
        let out = run("user-agent", json!({ "user_agent": firefox })).unwrap();
        assert_eq!(out.data["browser"]["name"], "Firefox");
        assert_eq!(out.data["engine"]["name"], "Gecko");
        assert_eq!(out.data["engine"]["version"], "133.0");
        assert_eq!(out.data["os"]["name"], "Linux");
        let edge = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36 Edg/131.0.2903.86";
        let out = run("user-agent", json!({ "user_agent": edge })).unwrap();
        assert_eq!(out.data["browser"]["name"], "Edge");
        assert_eq!(out.data["browser"]["version"], "131.0.2903.86");
        assert_eq!(out.data["os"]["name"], "macOS");
        let pixel = "Mozilla/5.0 (Linux; Android 14; Pixel 8 Pro) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.6778.81 Mobile Safari/537.36";
        let out = run("user-agent", json!({ "user_agent": pixel })).unwrap();
        assert_eq!(out.data["device"]["model"], "Pixel 8 Pro");
        assert_eq!(out.data["device"]["vendor"], "Google");
        assert_eq!(out.data["os"]["version"], "14");
        let bot = "Mozilla/5.0 (compatible; Googlebot/2.1; +http://www.google.com/bot.html)";
        let out = run("user-agent", json!({ "user_agent": bot })).unwrap();
        assert_eq!(out.data["is_bot"], true);
        let out = run("user-agent", json!({ "user_agent": "curl/8.7.1" })).unwrap();
        assert_eq!(out.data["browser"]["name"], "curl");
    }

    #[test]
    fn status_classes_and_misses() {
        assert_eq!(
            run("http-status", json!({ "query": "1xx" })).unwrap().data["count"],
            4
        );
        let out = run("http-status", json!({ "query": "5XX" })).unwrap();
        assert!(
            out.data["statuses"]
                .as_array()
                .unwrap()
                .iter()
                .all(|status| status["class"] == "Server error")
        );
        for bad in ["9xx", "abc", "0"] {
            let error = run("http-status", json!({ "query": bad })).unwrap_err();
            assert!(
                error.downcast_ref::<crate::spec::Invalid>().is_some(),
                "{bad}"
            );
        }
        let out = run("http-status", json!({ "query": "  404 " })).unwrap();
        assert_eq!(
            out.text,
            "404 Not Found\n    No resource exists at this URL.\n"
        );
    }

    #[test]
    fn mime_wildcards_and_case() {
        let out = run("mime-lookup", json!({ "query": "image/*" })).unwrap();
        assert!(out.data["preferred_extension"].is_null());
        assert!(
            out.data["extensions"]
                .as_array()
                .unwrap()
                .contains(&json!("png"))
        );
        let out = run("mime-lookup", json!({ "query": "font/woff2" })).unwrap();
        assert_eq!(
            out.text,
            "font/woff2\nPreferred extension: .woff2\nAll extensions: woff2"
        );
        let out = run("mime-lookup", json!({ "query": ".TAR.GZ" })).unwrap();
        assert_eq!(out.data["mime"], "application/gzip");
        assert!(run("mime-lookup", json!({ "query": "x-nope/zzz" })).is_err());
    }

    #[test]
    fn user_agent_text_and_bots() {
        let out = run("user-agent", json!({ "user_agent": "x" })).unwrap();
        assert_eq!(
            out.text,
            "Browser: unknown\nEngine:  unknown\nOS:      unknown\nDevice:  unknown"
        );
        let out = run(
            "user-agent",
            json!({ "user_agent": "Googlebot/2.1 (+http://www.google.com/bot.html)" }),
        )
        .unwrap();
        assert!(out.text.starts_with("Browser: Googlebot 2.1\n"));
        assert_eq!(out.data["is_bot"], true);
        let out = run(
            "user-agent",
            json!({ "user_agent": "Mozilla/5.0 (compatible; bingbot/2.0; +http://www.bing.com/bingbot.htm)" }),
        )
        .unwrap();
        assert_eq!(out.data["browser"]["name"], "Bingbot");
        assert_eq!(out.data["browser"]["major"], "2");
        let ipad = "Mozilla/5.0 (iPad; CPU OS 17_2 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) CriOS/120.0.6099.119 Mobile/15E148 Safari/604.1";
        let out = run("user-agent", json!({ "user_agent": ipad })).unwrap();
        assert_eq!(
            out.text,
            "Browser: Chrome 120.0.6099.119\nEngine:  WebKit 605.1.15\nOS:      iPadOS 17.2\nDevice:  tablet (Apple iPad)"
        );
        let samsung = "Mozilla/5.0 (Linux; Android 13; SM-S918B) AppleWebKit/537.36 (KHTML, like Gecko) SamsungBrowser/23.0 Chrome/115.0.0.0 Mobile Safari/537.36";
        let out = run("user-agent", json!({ "user_agent": samsung })).unwrap();
        assert_eq!(out.data["browser"]["name"], "Samsung Internet");
        assert_eq!(out.data["device"]["vendor"], "Samsung");
        assert_eq!(out.data["is_mobile"], true);
        let out = run(
            "user-agent",
            json!({ "user_agent": "python-requests/2.31.0" }),
        )
        .unwrap();
        assert_eq!(out.data["browser"]["name"], "Python requests");
        assert_eq!(out.data["browser"]["version"], "2.31.0");
    }
}
