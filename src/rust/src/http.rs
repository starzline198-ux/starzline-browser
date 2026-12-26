//! Web requests through Windows' own HTTP client, so proxies and certificates follow the PC's settings.
//! These block, so they are only called from background threads.
use crate::core::{Res, wide};
use std::ffi::c_void;
use windows::Win32::Networking::WinHttp::*;
use windows::core::{PCWSTR, w};

struct Handle(*mut c_void);
impl Drop for Handle { fn drop(&mut self) { if !self.0.is_null() { unsafe { let _ = WinHttpCloseHandle(self.0); } } } }
impl Handle { fn new(p: *mut c_void) -> Res<Self> { if p.is_null() { Err(windows::core::Error::from_thread().to_string()) } else { Ok(Self(p)) } } }

pub struct Request<'a> { pub method: &'a str, pub url: &'a str, pub headers: &'a [(&'a str, &'a str)], pub body: &'a [u8], pub timeout: i32 }
/// Sends a request and hands over the answer in pieces as it arrives. `piece` returns false to stop. Gives the status code.
pub fn send(r: &Request, mut piece: impl FnMut(&[u8]) -> bool) -> Res<u32> {
    let u = url::Url::parse(r.url).map_err(|e| e.to_string())?; let secure = u.scheme() == "https"; if !secure && u.scheme() != "http" { return Err("That isn't a web address.".into()) }
    let host = wide(u.host_str().unwrap_or("")); let path = wide(&u[url::Position::BeforePath..url::Position::AfterQuery]); let method = wide(r.method);
    let fail = |e: windows::core::Error| match e.code().0 as u32 & 0xFFFF { 12002 => "It took too long to answer.".to_string(), 12007 => "The address couldn't be found. Is this PC online?".into(), 12029 | 12030 => "Couldn't connect.".into(), 12175 => "The connection isn't secure.".into(), _ => e.message() };
    unsafe {
        let s = Handle::new(WinHttpOpen(w!("Starzline"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
        WinHttpSetTimeouts(s.0, r.timeout, r.timeout, r.timeout, r.timeout).map_err(fail)?;
        let c = Handle::new(WinHttpConnect(s.0, PCWSTR(host.as_ptr()), u.port_or_known_default().unwrap_or(443), 0))?;
        let q = Handle::new(WinHttpOpenRequest(c.0, PCWSTR(method.as_ptr()), PCWSTR(path.as_ptr()), None, None, std::ptr::null(), if secure { WINHTTP_FLAG_SECURE } else { WINHTTP_OPEN_REQUEST_FLAGS(0) }))?;
        // a key sent to one server must not follow a redirect to another
        if !r.headers.is_empty() { let never = WINHTTP_OPTION_REDIRECT_POLICY_NEVER.to_le_bytes(); WinHttpSetOption(Some(q.0), WINHTTP_OPTION_REDIRECT_POLICY, Some(&never)).map_err(fail)?; }
        let unpack = (WINHTTP_DECOMPRESSION_FLAG_GZIP | WINHTTP_DECOMPRESSION_FLAG_DEFLATE).to_le_bytes(); let _ = WinHttpSetOption(Some(q.0), WINHTTP_OPTION_DECOMPRESSION, Some(&unpack));
        let head: String = r.headers.iter().map(|(k, v)| format!("{k}: {}\r\n", v.replace(['\r', '\n'], ""))).collect(); let head: Vec<u16> = head.encode_utf16().collect();
        WinHttpSendRequest(q.0, (!head.is_empty()).then_some(&head[..]), (!r.body.is_empty()).then_some(r.body.as_ptr().cast()), r.body.len() as u32, r.body.len() as u32, 0).map_err(fail)?;
        WinHttpReceiveResponse(q.0, std::ptr::null_mut()).map_err(fail)?;
        let (mut code, mut len) = (0u32, 4u32);
        WinHttpQueryHeaders(q.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some((&raw mut code).cast()), &mut len, std::ptr::null_mut()).map_err(fail)?;
        let mut buf = vec![0u8; 16 * 1024];
        loop {
            // ask how much is waiting first, so words from Orb show up as they arrive instead of in blocks
            let mut n = 0; WinHttpQueryDataAvailable(q.0, &mut n).map_err(fail)?; if n == 0 { break }
            let mut got = 0; WinHttpReadData(q.0, buf.as_mut_ptr().cast(), n.min(buf.len() as u32), &mut got).map_err(fail)?;
            if got == 0 || !piece(&buf[..got as usize]) { break }
        }
        Ok(code)
    }
}
/// A small answer in one piece.
pub fn get(url: &str, timeout: i32) -> Res<Vec<u8>> {
    let mut out = vec![]; let code = send(&Request { method: "GET", url, headers: &[], body: &[], timeout }, |b| { out.extend_from_slice(b); out.len() < 4 << 20 })?;
    if (200..300).contains(&code) { Ok(out) } else { Err(format!("The server answered {code}")) }
}
