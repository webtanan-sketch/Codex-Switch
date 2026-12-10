use crate::{Error, Result, Settings};
use serde_json::json;

const IPPANEL_SEND_URL: &str = "https://edge.ippanel.com/v1/api/send";

pub fn valid_phone(value: &str) -> bool {
    let digits = value.strip_prefix('+').unwrap_or("");
    (8..=15).contains(&digits.len())
        && !digits.starts_with('0')
        && digits.bytes().all(|b| b.is_ascii_digit())
}

pub fn validate_settings(settings: &Settings, key: Option<&str>) -> Result<()> {
    if !settings.sms_enabled {
        return Ok(());
    }
    if key.is_none() && !settings.sms_configured {
        return Err(Error::SmsNotConfigured);
    }
    if !settings.sms_from.as_deref().is_some_and(valid_phone)
        || !settings.sms_recipient.as_deref().is_some_and(valid_phone)
    {
        return Err(Error::SmsNotConfigured);
    }
    Ok(())
}

pub fn send(settings: &Settings, api_key: &str, message: &str) -> Result<()> {
    send_to(IPPANEL_SEND_URL, settings, api_key, message)
}

fn send_to(url: &str, settings: &Settings, api_key: &str, message: &str) -> Result<()> {
    if message.trim().is_empty() || message.chars().count() > 1400 {
        return Err(Error::SmsFailed);
    }
    validate_settings(settings, Some(api_key))?;
    let body = json!({
        "sending_type": "webservice",
        "from_number": settings.sms_from.as_deref().ok_or(Error::SmsNotConfigured)?,
        "message": message,
        "params": {"recipients": [settings.sms_recipient.as_deref().ok_or(Error::SmsNotConfigured)?]}
    });
    // IPPanel Edge contract: https://ippanelcom.github.io/Edge-Document/fa/docs/send/webservice/
    // Keep the credential on the fixed endpoint; never follow redirects with it.
    let config = ureq::Agent::config_builder()
        .timeout_global(Some(std::time::Duration::from_secs(15)))
        .max_redirects(0)
        .build();
    let agent = ureq::Agent::new_with_config(config);
    let mut response = agent
        .post(url)
        .header("Authorization", api_key)
        .header("Content-Type", "application/json")
        .send_json(body)
        .map_err(|_| Error::SmsFailed)?;
    if response.status().as_u16() != 200 {
        return Err(Error::SmsFailed);
    }
    let result: serde_json::Value = response
        .body_mut()
        .with_config()
        .limit(64 * 1024)
        .read_json()
        .map_err(|_| Error::SmsFailed)?;
    if result
        .pointer("/meta/status")
        .and_then(serde_json::Value::as_bool)
        != Some(true)
        || !result
            .pointer("/data/message_outbox_ids")
            .and_then(serde_json::Value::as_array)
            .is_some_and(|ids| !ids.is_empty() && ids.iter().all(|id| id.as_u64().is_some()))
    {
        return Err(Error::SmsFailed);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_e164_numbers() {
        assert!(valid_phone("+989120000000"));
        assert!(!valid_phone("09120000000"));
        assert!(!valid_phone("+98 9120000000"));
        assert!(!valid_phone("+123"));
    }

    fn mock_server(response: &str) -> (String, std::thread::JoinHandle<String>) {
        use std::io::{Read, Write};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/api/send", listener.local_addr().unwrap());
        let response = response.to_owned();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                .unwrap();
            let mut received = Vec::new();
            let mut buffer = [0; 4096];
            loop {
                let len = stream.read(&mut buffer).unwrap();
                if len == 0 {
                    break;
                }
                received.extend_from_slice(&buffer[..len]);
                if let Some(header_end) = received.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&received[..header_end]);
                    let length: usize = header
                        .lines()
                        .find_map(|line| {
                            line.to_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|value| value.trim().parse().ok())
                        })
                        .unwrap();
                    if received.len() >= header_end + 4 + length {
                        break;
                    }
                }
            }
            write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", response.len(), response).unwrap();
            String::from_utf8(received).unwrap()
        });
        (url, handle)
    }

    #[test]
    fn sends_ippanel_contract_and_checks_application_level_acceptance() {
        let settings = Settings {
            sms_enabled: true,
            sms_from: Some("+983000505".into()),
            sms_recipient: Some("+989120000000".into()),
            ..Default::default()
        };
        let (url, handle) =
            mock_server(r#"{"meta":{"status":true},"data":{"message_outbox_ids":[123]}}"#);
        send_to(&url, &settings, "TEST_ONLY_KEY", "آزمایش").unwrap();
        let request = handle.join().unwrap();
        assert!(request.starts_with("POST /api/send HTTP/1.1"));
        assert!(request
            .to_lowercase()
            .contains("authorization: test_only_key"));
        let body: serde_json::Value =
            serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap();
        assert_eq!(body["sending_type"], "webservice");
        assert_eq!(body["params"]["recipients"][0], "+989120000000");
        for response in [
            r#"{"meta":{"status":false,"message":"PRIVATE_PROVIDER_RESPONSE"}}"#,
            r#"{"meta":{"status":true},"data":{}}"#,
        ] {
            let (url, handle) = mock_server(response);
            let error = send_to(&url, &settings, "TEST_ONLY_KEY", "آزمایش")
                .unwrap_err()
                .to_string();
            assert!(!error.contains("PRIVATE_PROVIDER_RESPONSE"));
            handle.join().unwrap();
        }
    }
}
