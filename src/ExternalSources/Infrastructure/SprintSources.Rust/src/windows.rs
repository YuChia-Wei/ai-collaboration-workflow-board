//! Keep Win32 handles and password buffers inside this adapter.
use crate::{
    Fault, Result,
    azure::{Endpoint, RESPONSE_LIMIT, Transport},
    profile::check_secret,
};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    ffi::c_void,
    path::{Component, Path, Prefix},
    ptr::{null, null_mut},
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::{ERROR_NOT_FOUND, GetLastError},
    Networking::WinHttp::*,
    Security::Credentials::*,
    Storage::FileSystem::GetDriveTypeW,
};
use zeroize::{Zeroize, Zeroizing};

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

pub fn local(path: &Path) -> Result<()> {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return Err("請選擇本機資料夾。".into());
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return Err("Sprint 設定不接受網路共用路徑。".into());
    };
    let drive = wide(&format!("{}:\\", letter as char));
    // SAFETY: drive is a NUL-terminated local drive root. Reject mapped and unknown drives.
    if !matches!(unsafe { GetDriveTypeW(drive.as_ptr()) }, 2 | 3 | 6) {
        return Err("請選擇可寫入的本機磁碟。".into());
    }
    Ok(())
}

fn last_error(message: &'static str) -> Fault {
    Fault {
        win32: Some(unsafe { GetLastError() }),
        ..message.into()
    }
}

pub fn save_credential(target: &str, binding: &str, token: &str) -> Result<()> {
    let mut target = wide(target);
    let mut user = wide("Workflow Board · Azure PAT");
    let mut blob = Zeroizing::new(binding.as_bytes().to_vec());
    blob.push(0);
    blob.extend_from_slice(token.as_bytes());
    let credential = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: target.as_mut_ptr(),
        UserName: user.as_mut_ptr(),
        CredentialBlob: blob.as_mut_ptr(),
        CredentialBlobSize: blob.len() as u32,
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    // SAFETY: Credential Manager copies the bounded blob and both wide strings synchronously.
    if unsafe { CredWriteW(&credential, 0) } == 0 {
        return Err(last_error("無法儲存 PAT，請改用僅本次工作階段。"));
    }
    Ok(())
}

pub fn read_credential(target: &str, binding: &str) -> Result<Zeroizing<String>> {
    let target = wide(target);
    let mut record = null_mut();
    // SAFETY: On success CredReadW returns one allocated credential owned by us.
    if unsafe { CredReadW(target.as_ptr(), CRED_TYPE_GENERIC, 0, &mut record) } == 0 {
        return Err(last_error("無法取得儲存的 PAT，請重新設定連線。"));
    }
    let error = "PAT 與目前的連線或權限不符，請在桌面版重新輸入。";
    // SAFETY: limit the byte span to the returned blob, copy before freeing it,
    // and never retain any Win32 pointer in the resulting connection.
    let token = unsafe {
        let cred = &*record;
        let mut result = None;
        if !cred.CredentialBlob.is_null() && (1..=2560).contains(&cred.CredentialBlobSize) {
            let bytes = std::slice::from_raw_parts_mut(
                cred.CredentialBlob,
                cred.CredentialBlobSize as usize,
            );
            result = bytes
                .strip_prefix(binding.as_bytes())
                .and_then(|b| b.strip_prefix(&[0]))
                .and_then(|b| std::str::from_utf8(b).ok())
                .map(|s| Zeroizing::new(s.to_owned()));
            bytes.zeroize();
        }
        CredFree(record.cast());
        result
    }
    .ok_or(error)?;
    check_secret(&token)?;
    Ok(token)
}

pub fn forget_credential(target: &str) -> Result<()> {
    let target = wide(target);
    // SAFETY: the only target the caller constructs is the per-profile application key.
    if unsafe { CredDeleteW(target.as_ptr(), CRED_TYPE_GENERIC, 0) } == 0 {
        let status = last_error("無法移除先前儲存的 PAT，請確認 Windows 認證管理員。");
        if status.win32 != Some(ERROR_NOT_FOUND) {
            return Err(status);
        }
    }
    Ok(())
}

pub(super) struct Handle(*mut c_void);
impl Handle {
    fn new(value: *mut c_void) -> Result<Self> {
        if value.is_null() {
            Err(network_error())
        } else {
            Ok(Self(value))
        }
    }
    fn option(&self, key: u32, value: u32) -> Result<()> {
        // SAFETY: only DWORD options are passed by this adapter.
        ok(unsafe {
            WinHttpSetOption(
                self.0,
                key,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            )
        })
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        // SAFETY: uniquely owned valid synchronous handle, closed only here.
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}

fn network_error() -> Fault {
    let mut e = last_error("無法完成連線，請核對網路、Proxy 和受信任的 HTTPS 憑證。");
    e.error = match e.win32 {
        Some(12002) => "連線或讀取逾時，請檢查伺服器與 Proxy。",
        Some(12007) => "找不到主機，請檢查集合網址、DNS 或公司網路。",
        Some(12175) => "HTTPS 憑證驗證失敗，請確認受信任的憑證鏈與主機名稱。",
        _ => e.error,
    };
    e
}
fn ok(success: i32) -> Result<()> {
    if success == 0 {
        Err(network_error())
    } else {
        Ok(())
    }
}

pub struct WinHttp {
    // Fields drop in declaration order. Close the connection before the session.
    server: Handle,
    _session: Handle,
    auth: Zeroizing<String>,
}

impl WinHttp {
    pub fn open(endpoint: &Endpoint, token: &str) -> Result<Self> {
        Self::open_root(&endpoint.root, token)
    }

    pub fn open_root(root: &url::Url, token: &str) -> Result<Self> {
        check_secret(token)?;
        let host = wide(root.host_str().ok_or("缺少主機名稱。")?);
        let port = root.port_or_known_default().ok_or("缺少連接埠。")?;
        let agent = wide("WorkflowBoard-Rust/0.1");
        // SAFETY: no async flag, no callbacks. WinHTTP copies the wide strings,
        // uses the Windows proxy resolver and the normal certificate chain checks.
        let session = Handle::new(unsafe {
            WinHttpOpen(
                agent.as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            )
        })?;
        ok(unsafe { WinHttpSetTimeouts(session.0, 5000, 10000, 15000, 20000) })?;
        session.option(WINHTTP_OPTION_CONNECT_RETRIES, 1)?;
        session.option(
            WINHTTP_OPTION_SECURE_PROTOCOLS,
            WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_2 | WINHTTP_FLAG_SECURE_PROTOCOL_TLS1_3,
        )?;
        let server = Handle::new(unsafe { WinHttpConnect(session.0, host.as_ptr(), port, 0) })?;
        let mut bytes = Zeroizing::new(Vec::with_capacity(1 + token.len()));
        bytes.push(b':');
        bytes.extend_from_slice(token.as_bytes());
        Ok(Self {
            server,
            _session: session,
            auth: Zeroizing::new(STANDARD.encode(&*bytes)),
        })
    }

    // Prepare the complete security policy before attaching any credentials.
    pub(super) fn prepare(&self, path: &str, method: &str) -> Result<Handle> {
        let method = wide(method);
        let object = wide(path);
        // SAFETY: all input paths are local, URL-encoded request targets. Handle
        // lifetimes and buffers encompass the complete synchronous operation.
        let request = Handle::new(unsafe {
            WinHttpOpenRequest(
                self.server.0,
                method.as_ptr(),
                object.as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE | WINHTTP_FLAG_ESCAPE_DISABLE | WINHTTP_FLAG_REFRESH,
            )
        })?;
        request.option(
            WINHTTP_OPTION_DISABLE_FEATURE,
            WINHTTP_DISABLE_REDIRECTS | WINHTTP_DISABLE_COOKIES | WINHTTP_DISABLE_AUTHENTICATION,
        )?;
        request.option(
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH,
        )?;
        request.option(
            WINHTTP_OPTION_REDIRECT_POLICY,
            WINHTTP_OPTION_REDIRECT_POLICY_NEVER,
        )?;
        Ok(request)
    }
}

impl Transport for WinHttp {
    fn exchange(
        &mut self,
        path: &str,
        body: Option<&[u8]>,
        kind: crate::azure::Request,
    ) -> Result<(u16, Vec<u8>)> {
        let start = Instant::now();
        let request = self.prepare(path, kind.method())?;
        let mut headers = Zeroizing::new(Vec::<u16>::with_capacity(240 + self.auth.len()));
        headers.extend(
            "Accept: application/json\r\nX-TFS-FedAuthRedirect: Suppress\r\nAuthorization: Basic "
                .encode_utf16(),
        );
        headers.extend(self.auth.encode_utf16());
        headers.extend("\r\n".encode_utf16());
        if body.is_some() {
            headers.extend(
                if kind.patch_body() {
                    "Content-Type: application/json-patch+json; charset=utf-8\r\n"
                } else {
                    "Content-Type: application/json; charset=utf-8\r\n"
                }
                .encode_utf16(),
            );
        }
        let data = body.unwrap_or_default();
        let count = u32::try_from(data.len()).map_err(|_| "請求過大。")?;
        let ptr = if data.is_empty() {
            null()
        } else {
            data.as_ptr().cast()
        };
        let mut status = 0u32;
        let mut length = size_of::<u32>() as u32;
        // SAFETY: lengths are UTF-16 units for headers and bytes for data.
        // No retry after SendRequest, including ERROR_WINHTTP_RESEND_REQUEST.
        unsafe {
            ok(WinHttpSendRequest(
                request.0,
                headers.as_ptr(),
                headers.len() as u32,
                ptr,
                count,
                count,
                0,
            ))?;
            ok(WinHttpReceiveResponse(request.0, null_mut()))?;
            ok(WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut length,
                null_mut(),
            ))?;
        }
        let status = u16::try_from(status).map_err(|_| "無效的 HTTP 狀態。")?;
        let mut reply = vec![];
        if (200..300).contains(&status) {
            let mut buffer = [0u8; 16384];
            loop {
                if start.elapsed() > Duration::from_secs(50) {
                    return Err("讀取來源逾時。".into());
                }
                let mut n = 0;
                // SAFETY: n starts at zero, at most buffer.len() bytes are writable.
                ok(unsafe {
                    WinHttpReadData(
                        request.0,
                        buffer.as_mut_ptr().cast(),
                        buffer.len() as u32,
                        &mut n,
                    )
                })?;
                if n == 0 {
                    break;
                }
                if reply.len() + n as usize > RESPONSE_LIMIT {
                    return Err("回覆過大，請改用單號查詢。".into());
                }
                reply.extend_from_slice(&buffer[..n as usize]);
            }
        }
        Ok((status, reply))
    }
}
