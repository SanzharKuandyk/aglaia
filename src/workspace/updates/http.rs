//! Native HTTPS GET streaming for GitHub Releases.
//! On Windows this uses WinHTTP directly so OS TLS certificates and system
//! proxy settings work with zero additional Rust networking crates.

#[cfg(windows)]
pub(super) fn get_stream(
    url: &str,
    accept: Option<&str>,
    max_bytes: u64,
    on_chunk: &mut impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<u32, String> {
    use std::ffi::c_void;
    use std::ptr;

    use windows_sys::Win32::Networking::WinHttp::{
        INTERNET_DEFAULT_HTTPS_PORT, WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, WINHTTP_FLAG_SECURE,
        WINHTTP_QUERY_FLAG_NUMBER, WINHTTP_QUERY_STATUS_CODE, WinHttpCloseHandle, WinHttpConnect,
        WinHttpOpen, WinHttpOpenRequest, WinHttpQueryHeaders, WinHttpReadData,
        WinHttpReceiveResponse, WinHttpSendRequest, WinHttpSetTimeouts,
    };

    struct Handle(*mut c_void);
    impl Drop for Handle {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: `self.0` is a live WinHTTP handle owned solely by `Handle`.
                unsafe {
                    WinHttpCloseHandle(self.0);
                }
            }
        }
    }

    let (host, path) = split_https_url(url)?;
    let agent = wide(&format!("Insomnia/{}", super::current_version()));
    let host_w = wide(host);
    let path_w = wide(path);
    let verb_w = wide("GET");
    let headers_w = accept.map(|value| wide(&format!("Accept: {value}\r\n")));

    // SAFETY: All pointers are valid NUL-terminated UTF-16 buffers or null,
    // and every handle is released on drop via `Handle`.
    unsafe {
        let session = Handle(WinHttpOpen(
            agent.as_ptr(),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            ptr::null(),
            ptr::null(),
            0,
        ));
        if session.0.is_null() {
            return Err("Could not initialize Windows HTTPS client".into());
        }
        let _ = WinHttpSetTimeouts(session.0, 10_000, 10_000, 15_000, 30_000);

        let connect = Handle(WinHttpConnect(
            session.0,
            host_w.as_ptr(),
            INTERNET_DEFAULT_HTTPS_PORT,
            0,
        ));
        if connect.0.is_null() {
            return Err("Could not connect to GitHub Releases".into());
        }

        let request = Handle(WinHttpOpenRequest(
            connect.0,
            verb_w.as_ptr(),
            path_w.as_ptr(),
            ptr::null(),
            ptr::null(),
            ptr::null(),
            WINHTTP_FLAG_SECURE,
        ));
        if request.0.is_null() {
            return Err("Could not open HTTPS request".into());
        }

        let (hdr_ptr, hdr_len) = match &headers_w {
            Some(buf) => (buf.as_ptr(), (buf.len() - 1) as u32),
            None => (ptr::null(), 0),
        };
        if WinHttpSendRequest(request.0, hdr_ptr, hdr_len, ptr::null(), 0, 0, 0) == 0 {
            return Err("Could not reach GitHub Releases (check your internet connection)".into());
        }
        if WinHttpReceiveResponse(request.0, ptr::null_mut()) == 0 {
            return Err("No response from GitHub Releases".into());
        }

        let mut status: u32 = 0;
        let mut status_size = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            ptr::null(),
            (&mut status as *mut u32).cast::<c_void>(),
            &mut status_size,
            ptr::null_mut(),
        ) == 0
        {
            return Err("Could not read HTTP status from GitHub Releases".into());
        }
        if status != 200 {
            return Ok(status);
        }

        let mut buf = vec![0u8; 64 * 1024];
        let mut total: u64 = 0;
        loop {
            let mut read: u32 = 0;
            if WinHttpReadData(
                request.0,
                buf.as_mut_ptr().cast::<c_void>(),
                buf.len() as u32,
                &mut read,
            ) == 0
            {
                return Err("Download interrupted before completion".into());
            }
            if read == 0 {
                break;
            }
            total = total.saturating_add(u64::from(read));
            if total > max_bytes {
                return Err("Release download exceeded safety size limit".into());
            }
            on_chunk(&buf[..read as usize])?;
        }
        Ok(status)
    }
}

#[cfg(not(windows))]
pub(super) fn get_stream(
    _url: &str,
    _accept: Option<&str>,
    _max_bytes: u64,
    _on_chunk: &mut impl FnMut(&[u8]) -> Result<(), String>,
) -> Result<u32, String> {
    Err("Automatic Windows updates are only available on Windows".into())
}

#[cfg(windows)]
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(super) fn split_https_url(url: &str) -> Result<(&str, &str), String> {
    let rest = url
        .strip_prefix("https://")
        .ok_or_else(|| "Release URL must use HTTPS".to_owned())?;
    let (host, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if host.is_empty()
        || host.contains('@')
        || host.contains(':')
        || host.contains(char::is_whitespace)
    {
        return Err("Unsupported release host".into());
    }
    Ok((host, path))
}

#[cfg(test)]
mod tests {
    use super::split_https_url;

    #[test]
    fn splits_valid_https_urls_and_rejects_plain_http() {
        assert_eq!(
            split_https_url("https://api.github.com/repos/SanzharKuandyk/insomnia/releases/latest"),
            Ok((
                "api.github.com",
                "/repos/SanzharKuandyk/insomnia/releases/latest"
            ))
        );
        assert!(split_https_url("http://github.com/file.exe").is_err());
        assert!(split_https_url("https://user@github.com/file.exe").is_err());
        assert!(split_https_url("https://github.com:8443/file.exe").is_err());
    }
}
