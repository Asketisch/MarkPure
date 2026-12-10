//! 图片远程上传（Remote 模式）与 SSRF 防护。
//!
//! 上传以 multipart POST 发送 `image` 字段，期望服务器返回
//! JSON `{ "url": "..." }`（或裸 http URL）。归一化与 multipart 构造
//! 来自 `ingest` seam；这里只负责 URL 分类与网络传输，两者都可注入。

use crate::ingest::{self, NormalizedImage};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, ToSocketAddrs};

/// 远程上传结果（公共返回类型，签名保持不变）。
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteUploadResult {
    pub url: String,
    pub success: bool,
    pub error: Option<String>,
}

/// DNS 解析注入点：返回主机名对应的全部 IP。测试可注入固定结果，
/// 从而在没有 DNS / 网络的情况下验证 SSRF 分类。
pub(crate) type Resolver = fn(&str) -> Result<Vec<IpAddr>, String>;

/// 默认解析器（生产环境）。
fn default_resolver(host: &str) -> Result<Vec<IpAddr>, String> {
    format!("{}:80", host)
        .to_socket_addrs()
        .map(|addrs| addrs.map(|a| a.ip()).collect())
        .map_err(|e| format!("failed to resolve upload host: {}", e))
}

/// 传输注入点：发送 multipart 请求并返回响应体文本。
pub(crate) trait Transport {
    fn post(&self, url: &str, body: &[u8], content_type: &str, api_key: Option<&str>)
        -> Result<String, String>;
}

/// 生产传输：ureq 3，关闭重定向、30s 超时、限制响应体大小。
pub(crate) struct HttpTransport;

impl Transport for HttpTransport {
    fn post(
        &self,
        url: &str,
        body: &[u8],
        content_type: &str,
        api_key: Option<&str>,
    ) -> Result<String, String> {
        let mut request = ureq::post(url)
            .config()
            .timeout_per_call(Some(std::time::Duration::from_secs(30)))
            .max_redirects(0)
            .build()
            .header("Content-Type", content_type);

        if let Some(key) = api_key {
            request = request.header("Authorization", &format!("Bearer {}", key));
        }

        let response = request.send(body).map_err(|e| format!("Upload failed: {}", e))?;
        let mut resp_body = response.into_body();
        Ok(resp_body
            .with_config()
            .limit(64 * 1024)
            .read_to_string()
            .unwrap_or_default())
    }
}

/// 判断 IP 是否为私有 / 内部地址（未指定、环回、私网、
/// 链路本地、CGNAT、测试网段及多播 / 保留地址）。
fn is_disallowed_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            let o = v4.octets();
            o[0] == 0
                || o[0] == 10
                || o[0] == 127
                || (o[0] == 169 && o[1] == 254)
                || (o[0] == 172 && (16..=31).contains(&o[1]))
                || (o[0] == 192 && o[1] == 168)
                || (o[0] == 100 && (64..=127).contains(&o[1]))
                || (o[0] == 198 && (18..=19).contains(&o[1]))
                || o[0] >= 224
        }
        IpAddr::V6(v6) => {
            if let Some(mapped) = v6.to_ipv4() {
                return is_disallowed_ip(IpAddr::V4(mapped));
            }
            v6.is_unspecified()
                || v6.is_loopback()
                || (v6.segments()[0] & 0xFE00) == 0xFC00
                || (v6.segments()[0] & 0xFFC0) == 0xFE80
        }
    }
}

/// SSRF 分类：scheme / 主机名字符串检查 + IP 字面量精确判定 +
/// 主机名的注入解析结果逐一判定。不触碰网络即可测试。
pub(crate) fn classify_upload_url(url: &str, resolve: Resolver) -> std::result::Result<(), String> {
    let parsed = url::Url::parse(url).map_err(|e| format!("invalid URL: {}", e))?;
    match parsed.scheme() {
        "http" | "https" => {}
        _ => return Err(format!("unsupported URL scheme: {}", parsed.scheme())),
    }

    let host = parsed.host_str().ok_or("upload URL has no host")?;
    let host_lower = host.to_lowercase();
    if host_lower == "localhost"
        || host_lower.ends_with(".internal")
        || host_lower.ends_with(".local")
    {
        return Err("upload URL points to an internal/private address".into());
    }

    // IP 字面量（含 url crate 规范化后的简写形式）：精确判定。
    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_disallowed_ip(ip) {
            return Err("upload URL points to an internal/private address".into());
        }
        return Ok(());
    }

    // 主机名：用注入的解析器逐一检查，任意一个内部地址即拒绝。
    for ip in resolve(host)? {
        if is_disallowed_ip(ip) {
            return Err("upload URL resolves to an internal/private address".into());
        }
    }
    Ok(())
}

/// 公共入口：归一化输入后走完整上传路径（生产 resolver + 生产传输）。
/// 签名保持不变。
pub fn upload_image_remote(
    base64_data: &str,
    upload_url: &str,
    api_key: Option<&str>,
) -> RemoteUploadResult {
    let img = match ingest::normalize(base64_data, None) {
        Ok(img) => img,
        Err(e) => return failure(e.to_string()),
    };
    upload_normalized(&img, upload_url, api_key, default_resolver, &HttpTransport)
}

/// 深 seam：消费一个归一化值，注入 resolver / transport 完成上传。
/// 测试可用固定 resolver 与假传输验证完整路径而无需 DNS / 网络。
pub(crate) fn upload_normalized<T: Transport>(
    img: &NormalizedImage,
    upload_url: &str,
    api_key: Option<&str>,
    resolve: Resolver,
    transport: &T,
) -> RemoteUploadResult {
    if let Err(e) = classify_upload_url(upload_url, resolve) {
        return failure(e);
    }

    let boundary = format!("----MarkPureBoundary{}", ingest::generate_timestamp());
    let content_type = format!("multipart/form-data; boundary={}", boundary);
    let body = ingest::build_multipart(img, &boundary);

    match transport.post(upload_url, &body, &content_type, api_key) {
        Ok(text) => parse_response(&text),
        Err(e) => failure(e),
    }
}

/// 从响应文本提取 URL（JSON 的 url/link/image_url/data/src 字段，或裸 URL）。
fn parse_response(body_text: &str) -> RemoteUploadResult {
    if let Ok(json) = serde_json::from_str::<serde_json::Value>(body_text) {
        if let Some(url) = json.get("url").and_then(|v| v.as_str()) {
            return RemoteUploadResult { url: url.to_string(), success: true, error: None };
        }
        for field in &["link", "image_url", "data", "src"] {
            if let Some(url) = json.get(*field).and_then(|v| v.as_str()) {
                return RemoteUploadResult { url: url.to_string(), success: true, error: None };
            }
        }
    }

    let trimmed = body_text.trim().to_string();
    if trimmed.starts_with("http") {
        RemoteUploadResult { url: trimmed, success: true, error: None }
    } else {
        // 截取错误摘要时回退到字符边界，避免切在 UTF-8 多字节中间。
        let mut end = 200usize.min(body_text.len());
        while end > 0 && !body_text.is_char_boundary(end) {
            end -= 1;
        }
        failure(format!("Could not extract URL from response: {}", &body_text[..end]))
    }
}

fn failure(error: String) -> RemoteUploadResult {
    RemoteUploadResult { url: String::new(), success: false, error: Some(error) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn public_resolver(_host: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec!["93.184.216.34".parse().unwrap()])
    }
    fn internal_resolver(_host: &str) -> Result<Vec<IpAddr>, String> {
        Ok(vec!["10.0.0.5".parse().unwrap()])
    }

    struct FakeTransport {
        response: String,
    }
    impl Transport for FakeTransport {
        fn post(
            &self,
            _url: &str,
            _body: &[u8],
            _content_type: &str,
            _api_key: Option<&str>,
        ) -> Result<String, String> {
            Ok(self.response.clone())
        }
    }

    #[test]
    fn ssrf_rejects_private_literal_without_network() {
        assert!(classify_upload_url("http://127.0.0.1/x", public_resolver).is_err());
        assert!(classify_upload_url("http://2130706433/x", public_resolver).is_err());
        assert!(classify_upload_url("http://example.com", public_resolver).is_ok());
    }

    #[test]
    fn ssrf_rejects_internal_hostname_without_dns() {
        // 注入固定 resolver：无需 DNS / 网络即可验证分类。
        let err = classify_upload_url("http://upload.example.com/x", internal_resolver).unwrap_err();
        assert!(err.contains("internal/private"), "{}", err);
        assert!(classify_upload_url("http://upload.example.com/x", public_resolver).is_ok());
    }

    #[test]
    fn upload_normalized_uses_injected_transport() {
        // 从一个归一化值出发，完整远程路径（分类 + multipart + 解析）
        // 在无网络条件下成功。
        let b64 = base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            b"\x89PNG\r\n\x1a\n-fake-",
        );
        let img = ingest::normalize(&b64, None).unwrap();
        let transport = FakeTransport { response: "{\"url\":\"https://cdn.example/x.png\"}".into() };
        let result = upload_normalized(
            &img,
            "http://upload.example.com",
            None,
            public_resolver,
            &transport,
        );
        assert!(result.success);
        assert_eq!(result.url, "https://cdn.example/x.png");
    }
}
