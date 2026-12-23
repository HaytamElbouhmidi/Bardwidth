//! Bardwidth v0.22.0 | Transport for public YouTube thumbnails.

#[cfg(any(windows, target_os = "linux", test))]
fn thumbnail_path(video_id: &str) -> Option<String> {
    (video_id.len() == 11
        && video_id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
    .then(|| format!("/vi/{video_id}/mqdefault.jpg"))
}

#[cfg(not(any(windows, target_os = "linux")))]
pub fn thumbnail(_video_id: &str) -> Option<Vec<u8>> {
    None
}

#[cfg(target_os = "linux")]
#[cfg_attr(test, allow(dead_code))]
pub fn thumbnail(video_id: &str) -> Option<Vec<u8>> {
    use std::{sync::OnceLock, time::Duration};
    use ureq::{
        Agent,
        config::Config,
        tls::{RootCerts, TlsConfig, TlsProvider},
    };
    const MAX_BYTES: u64 = 512 * 1024;
    static THUMBNAIL_HTTP: OnceLock<Agent> = OnceLock::new();
    let resource = thumbnail_path(video_id)?;
    let client = THUMBNAIL_HTTP.get_or_init(|| {
        let tls = TlsConfig::builder()
            .provider(TlsProvider::NativeTls)
            .root_certs(RootCerts::PlatformVerifier)
            .build();
        Agent::new_with_config(
            Config::builder()
                .tls_config(tls)
                .https_only(true)
                .proxy(linux_https_proxy())
                .max_redirects(0)
                .timeout_global(Some(Duration::from_secs(5)))
                .build(),
        )
    });
    let mut response = client
        .get(format!("https://i.ytimg.com{resource}"))
        .header("Accept", "image/jpeg")
        .header(
            "User-Agent",
            concat!("Bardwidth/", env!("CARGO_PKG_VERSION")),
        )
        .call()
        .ok()?;
    let mime = response.headers().get("content-type")?.to_str().ok()?;
    if response.status() != 200
        || !mime
            .split(';')
            .next()?
            .trim()
            .eq_ignore_ascii_case("image/jpeg")
    {
        return None;
    }
    let bytes = response
        .body_mut()
        .with_config()
        .limit(MAX_BYTES)
        .read_to_vec()
        .ok()?;
    bytes.starts_with(&[0xFF, 0xD8, 0xFF]).then_some(bytes)
}

#[cfg(target_os = "linux")]
pub(crate) fn linux_https_proxy() -> Option<ureq::Proxy> {
    use std::env;
    use ureq::Proxy;

    // Prefer the HTTPS-specific proxy for these HTTPS-only downloads.
    let selected = ["https_proxy", "HTTPS_PROXY"]
        .into_iter()
        .filter_map(|key| env::var(key).ok())
        .find_map(|value| Proxy::new(&value).ok());
    let Some(proxy) = selected else {
        return Proxy::try_from_env();
    };
    let mut builder = Proxy::builder(proxy.protocol())
        .host(proxy.host())
        .port(proxy.port());
    if let Some(username) = proxy.username() {
        builder = builder.username(username);
    }
    if let Some(password) = proxy.password() {
        builder = builder.password(password);
    }
    let no_proxy = env::var("no_proxy").or_else(|_| env::var("NO_PROXY"));
    if let Ok(rules) = no_proxy {
        for rule in rules.split(',') {
            builder = builder.no_proxy(rule.trim());
        }
    }
    builder.build().ok()
}

#[cfg(windows)]
#[cfg_attr(test, allow(unused_imports))]
pub use win::thumbnail;

#[cfg(windows)]
mod win {
    use super::thumbnail_path;
    use image::{ImageFormat, ImageReader};
    use std::{
        ffi::c_void,
        io::Cursor,
        ptr::{NonNull, null, null_mut},
        time::{Duration, Instant},
    };
    use windows_sys::{Win32::Networking::WinHttp::*, w};

    const MAX_BYTES: usize = 512 * 1024;
    const TIMEOUT_MS: i32 = 1_500;
    const REQUEST_BUDGET: Duration = Duration::from_secs(5);
    const DWORD_BYTES: u32 = size_of::<u32>() as u32;

    struct Handle(NonNull<c_void>);

    impl Handle {
        fn new(raw: *mut c_void) -> Option<Self> {
            NonNull::new(raw).map(Self)
        }

        fn raw(&self) -> *mut c_void {
            self.0.as_ptr()
        }

        fn set_dword(&self, option: u32, flags: u32) -> Option<()> {
            // The handle is open and the option reads one DWORD from flags.
            let ok = unsafe {
                WinHttpSetOption(self.raw(), option, (&raw const flags).cast(), DWORD_BYTES)
            };
            (ok != 0).then_some(())
        }

        fn number_header(&self, header: u32) -> Option<u32> {
            let mut value = 0_u32;
            let mut len = DWORD_BYTES;
            // The number flag requests a DWORD and the output buffer holds one.
            let ok = unsafe {
                WinHttpQueryHeaders(
                    self.raw(),
                    header | WINHTTP_QUERY_FLAG_NUMBER,
                    null(),
                    (&raw mut value).cast(),
                    &mut len,
                    null_mut(),
                )
            };
            (ok != 0).then_some(value)
        }

        fn has_jpeg_content_type(&self) -> bool {
            let mut content_type = [0_u16; 64];
            let mut len = size_of_val(&content_type) as u32;
            // WinHTTP writes at most len bytes to the UTF-16 output buffer.
            let ok = unsafe {
                WinHttpQueryHeaders(
                    self.raw(),
                    WINHTTP_QUERY_CONTENT_TYPE,
                    null(),
                    content_type.as_mut_ptr().cast(),
                    &mut len,
                    null_mut(),
                )
            };
            ok != 0
                && String::from_utf16_lossy(&content_type)
                    .trim_end_matches('\0')
                    .split(';')
                    .next()
                    .is_some_and(|kind| kind.trim().eq_ignore_ascii_case("image/jpeg"))
        }
    }

    impl Drop for Handle {
        fn drop(&mut self) {
            // Each non-null handle has one owner and is closed exactly once.
            unsafe { WinHttpCloseHandle(self.raw()) };
        }
    }

    pub fn thumbnail(video_id: &str) -> Option<Vec<u8>> {
        let path = thumbnail_path(video_id)?;
        let path: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let deadline = Instant::now() + REQUEST_BUDGET;

        // All input strings are null terminated. Parent handles outlive their children.
        let session = Handle::new(unsafe {
            WinHttpOpen(
                w!("Bardwidth/0.6.0"),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            )
        })?;
        if unsafe {
            WinHttpSetTimeouts(
                session.raw(),
                TIMEOUT_MS,
                TIMEOUT_MS,
                TIMEOUT_MS,
                TIMEOUT_MS,
            )
        } == 0
        {
            return None;
        }
        let connection = Handle::new(unsafe {
            WinHttpConnect(
                session.raw(),
                w!("i.ytimg.com"),
                INTERNET_DEFAULT_HTTPS_PORT,
                0,
            )
        })?;
        let accept = [w!("image/jpeg"), null()];
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                connection.raw(),
                w!("GET"),
                path.as_ptr(),
                null(),
                null(),
                accept.as_ptr(),
                WINHTTP_FLAG_SECURE,
            )
        })?;
        request.set_dword(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_AUTHENTICATION,
        )?;

        // The request is synchronous and carries no custom headers, body, or context.
        if unsafe { WinHttpSendRequest(request.raw(), null(), 0, null(), 0, 0, 0) } == 0
            || unsafe { WinHttpReceiveResponse(request.raw(), null_mut()) } == 0
            || request.number_header(WINHTTP_QUERY_STATUS_CODE)? != 200
            || !request.has_jpeg_content_type()
        {
            return None;
        }
        if request
            .number_header(WINHTTP_QUERY_CONTENT_LENGTH)
            .is_some_and(|size| size as usize > MAX_BYTES)
        {
            return None;
        }
        let jpeg = read_body(&request, deadline)?;
        if !jpeg.starts_with(&[0xff, 0xd8, 0xff]) {
            return None;
        }
        let reader = ImageReader::with_format(Cursor::new(&jpeg), ImageFormat::Jpeg);
        (reader.into_dimensions().ok()? == (320, 180)).then_some(jpeg)
    }

    fn read_body(request: &Handle, deadline: Instant) -> Option<Vec<u8>> {
        let mut buffer = [0_u8; 8192];
        let mut bytes = Vec::new();
        while Instant::now() < deadline {
            if bytes.len() == MAX_BYTES {
                let mut available = 0;
                // Check for end of stream without asking for a body byte beyond the limit.
                let ok = unsafe { WinHttpQueryDataAvailable(request.raw(), &mut available) };
                return (ok != 0 && available == 0).then_some(bytes);
            }

            let len = buffer.len().min(MAX_BYTES - bytes.len()) as u32;
            let mut received = 0;
            // The request is synchronous and len never exceeds the output buffer size.
            let ok = unsafe {
                WinHttpReadData(
                    request.raw(),
                    buffer.as_mut_ptr().cast(),
                    len,
                    &mut received,
                )
            };
            if ok == 0 {
                return None;
            }
            if received == 0 {
                return Some(bytes);
            }
            bytes.extend_from_slice(&buffer[..received as usize]);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::thumbnail_path;

    #[test]
    fn builds_only_the_fixed_thumbnail_path() {
        assert_eq!(
            thumbnail_path("Ab_cd-Ef123").as_deref(),
            Some("/vi/Ab_cd-Ef123/mqdefault.jpg")
        );
    }

    #[cfg(windows)]
    #[test]
    #[ignore = "requires internet access to the public YouTube thumbnail service"]
    fn windows_can_fetch_a_public_thumbnail() {
        // The public example ID in the YouTube Data API overview.
        let image = super::thumbnail("7lCDEYXw3mM").expect("YouTube thumbnail unavailable");
        assert!(image.starts_with(&[0xff, 0xd8, 0xff]));
    }

    #[test]
    fn rejects_bad_lengths_and_url_injection() {
        for invalid in [
            "",
            "Ab_cd-Ef12",
            "Ab_cd-Ef1234",
            "Ab_cd/Ef123",
            "Ab_cd?Ef123",
            "Ab_cd#Ef123",
            "Ab_cd%Ef123",
            "Ab_cd\0Ef123",
            "Ab_cd\nEf123",
            "Ab_cdéf123",
            "https://i.ytimg.com/vi/Ab_cd-Ef123/mqdefault.jpg",
        ] {
            assert!(thumbnail_path(invalid).is_none(), "{invalid:?}");
        }
    }
}
