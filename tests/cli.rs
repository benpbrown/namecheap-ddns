use assert_cmd::cargo;
use assert_cmd::prelude::*;
use predicates::prelude::*;
use std::process::Command;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn success_response(ip: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-16"?>
        <interface-response>
            <Command>SETDNSHOST</Command>
            <Language>eng</Language>
            <IP>{ip}</IP>
            <ErrCount>0</ErrCount>
            <errors />
            <ResponseCount>0</ResponseCount>
            <responses />
            <Done>true</Done>
            <debug><![CDATA[]]></debug>
        </interface-response>"#
    )
}

fn error_response(error_message: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="utf-16"?>
        <interface-response>
            <Command>SETDNSHOST</Command>
            <Language>eng</Language>
            <ErrCount>1</ErrCount>
            <errors>
                <Err1>{error_message}</Err1>
            </errors>
            <ResponseCount>1</ResponseCount>
            <responses>
                <response>
                    <Description>{error_message}</Description>
                    <ResponseNumber>304156</ResponseNumber>
                    <ResponseString>Validation error</ResponseString>
                </response>
            </responses>
            <Done>true</Done>
            <debug><![CDATA[]]></debug>
        </interface-response>"#
    )
}

fn multiple_errors_response() -> String {
    r#"<?xml version="1.0" encoding="utf-16"?>
        <interface-response>
            <Command>SETDNSHOST</Command>
            <Language>eng</Language>
            <ErrCount>2</ErrCount>
            <errors>
                <Err1>First error message</Err1>
                <Err2>Second error message</Err2>
            </errors>
            <ResponseCount>2</ResponseCount>
            <responses />
            <Done>true</Done>
            <debug><![CDATA[]]></debug>
        </interface-response>"#
        .to_string()
}

fn success_response_missing_ip() -> String {
    r#"<?xml version="1.0" encoding="utf-16"?>
        <interface-response>
            <Command>SETDNSHOST</Command>
            <Language>eng</Language>
            <ErrCount>0</ErrCount>
            <errors />
            <ResponseCount>0</ResponseCount>
            <responses />
            <Done>true</Done>
            <debug><![CDATA[]]></debug>
        </interface-response>"#
        .to_string()
}

fn error_response_missing_message() -> String {
    r#"<?xml version="1.0" encoding="utf-16"?>
        <interface-response>
            <Command>SETDNSHOST</Command>
            <Language>eng</Language>
            <ErrCount>1</ErrCount>
            <errors />
            <ResponseCount>0</ResponseCount>
            <responses />
            <Done>true</Done>
            <debug><![CDATA[]]></debug>
        </interface-response>"#
        .to_string()
}

#[test]
fn missing_required_domain() {
    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args(["--subdomain", "test", "--token", "secret"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--domain"));
}

#[test]
fn missing_required_subdomain() {
    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args(["--domain", "example.com", "--token", "secret"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--subdomain"));
}

#[test]
fn missing_required_token() {
    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args(["--domain", "example.com", "--subdomain", "test"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("--token"));
}

#[test]
fn help_output() {
    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "Updates the A + Dynamic DNS records",
        ));
}

#[test]
fn version_output() {
    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .arg("--version")
        .assert()
        .success()
        .stdout(predicate::str::contains("namecheap-ddns"));
}

#[async_std::test]
async fn successful_update() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .and(query_param("domain", "example.com"))
        .and(query_param("host", "test"))
        .and(query_param("password", "secret"))
        .respond_with(ResponseTemplate::new(200).set_body_string(success_response("1.2.3.4")))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "secret",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "test.example.com IP address updated to: 1.2.3.4",
        ));
}

#[async_std::test]
async fn successful_update_with_custom_ip() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .and(query_param("domain", "example.com"))
        .and(query_param("host", "test"))
        .and(query_param("password", "secret"))
        .and(query_param("ip", "5.6.7.8"))
        .respond_with(ResponseTemplate::new(200).set_body_string(success_response("5.6.7.8")))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "secret",
            "--ip",
            "5.6.7.8",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "test.example.com IP address updated to: 5.6.7.8",
        ));
}

#[async_std::test]
async fn api_error_response() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(error_response("Passwords do not match")),
        )
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "wrong",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Passwords do not match"));
}

#[async_std::test]
async fn api_multiple_errors_do_not_echo_untrusted_text() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .respond_with(ResponseTemplate::new(200).set_body_string(multiple_errors_response()))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "token",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Namecheap rejected the update"))
        .stderr(predicate::str::contains("First error message").not());
}

#[async_std::test]
async fn multiple_subdomains() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .and(query_param("domain", "example.com"))
        .and(query_param("host", "www"))
        .and(query_param("password", "secret"))
        .respond_with(ResponseTemplate::new(200).set_body_string(success_response("1.2.3.4")))
        .expect(1)
        .mount(&mock_server)
        .await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .and(query_param("domain", "example.com"))
        .and(query_param("host", "api"))
        .and(query_param("password", "secret"))
        .respond_with(ResponseTemplate::new(200).set_body_string(success_response("1.2.3.4")))
        .expect(1)
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "www,api",
            "--token",
            "secret",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "www.example.com IP address updated to: 1.2.3.4",
        ))
        .stdout(predicate::str::contains(
            "api.example.com IP address updated to: 1.2.3.4",
        ));
}

#[async_std::test]
async fn env_var_configuration() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .and(query_param("domain", "env.example.com"))
        .and(query_param("host", "test"))
        .and(query_param("password", "env_token"))
        .respond_with(ResponseTemplate::new(200).set_body_string(success_response("1.2.3.4")))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .env(
            "NAMECHEAP_DDNS_API_URL",
            format!("{}/update", mock_server.uri()),
        )
        .env("NAMECHEAP_DDNS_DOMAIN", "env.example.com")
        .env("NAMECHEAP_DDNS_SUBDOMAIN", "test")
        .env("NAMECHEAP_DDNS_TOKEN", "env_token")
        .assert()
        .success()
        .stdout(predicate::str::contains(
            "test.env.example.com IP address updated to: 1.2.3.4",
        ));
}

#[async_std::test]
async fn api_success_but_missing_ip() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .respond_with(ResponseTemplate::new(200).set_body_string(success_response_missing_ip()))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "secret",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Missing IP address in response"));
}

#[async_std::test]
async fn api_error_but_missing_message() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .respond_with(ResponseTemplate::new(200).set_body_string(error_response_missing_message()))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "secret",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Failed with unknown error"));
}

#[async_std::test]
async fn api_malformed_response() {
    let mock_server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/update"))
        .respond_with(ResponseTemplate::new(200).set_body_string("not valid xml"))
        .mount(&mock_server)
        .await;

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args([
            "--api-url",
            &format!("{}/update", mock_server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            "test",
            "--token",
            "secret",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("Failed to parse API response"));
}

fn update_command(server: &MockServer, hosts: &str) -> Command {
    let mut cmd = Command::new(cargo::cargo_bin!("namecheap-ddns"));
    cmd.env_remove("NAMECHEAP_DDNS_IP")
        .env("NAMECHEAP_DDNS_TOKEN", "test-ddns-secret")
        .args([
            "--api-url",
            &format!("{}/update", server.uri()),
            "--domain",
            "example.com",
            "--subdomain",
            hosts,
        ]);
    cmd
}

#[async_std::test]
async fn retries_only_the_failed_host_with_the_same_parameters() {
    let server = MockServer::start().await;
    let ip = "192.0.2.1";
    let success = ResponseTemplate::new(200).set_body_string(success_response(ip));
    Mock::given(query_param("host", "www"))
        .respond_with(success.clone())
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(query_param("host", "api"))
        .respond_with(ResponseTemplate::new(503).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(query_param("host", "api"))
        .respond_with(success)
        .expect(1)
        .mount(&server)
        .await;

    update_command(&server, "www,api")
        .args(["--ip", ip])
        .assert()
        .success()
        .stderr(predicate::str::contains("503"))
        .stderr(predicate::str::contains("test-ddns-secret").not());

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 3);
    assert_eq!(requests[1].url, requests[2].url);
    assert_eq!(requests[1].url.query_pairs().count(), 4);
    let mut params = requests[1].url.query_pairs();
    assert!(params.any(|(k, v)| k == "ip" && v == ip));
}

#[async_std::test]
async fn stops_after_three_attempts_even_when_the_body_claims_success() {
    let server = MockServer::start().await;
    Mock::given(path("/update"))
        .and(query_param("host", "home"))
        .respond_with(ResponseTemplate::new(502).set_body_string(success_response("1.2.3.4")))
        .expect(3)
        .mount(&server)
        .await;
    update_command(&server, "home,next")
        .assert()
        .failure()
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("502"))
        .stderr(predicate::str::contains("test-ddns-secret").not());
    assert_eq!(server.received_requests().await.unwrap().len(), 3);
}

#[async_std::test]
async fn permanent_errors_and_long_retry_after_do_not_replay() {
    for response in [
        ResponseTemplate::new(401).set_body_string(success_response("1.2.3.4")),
        ResponseTemplate::new(429).insert_header("Retry-After", "120"),
        ResponseTemplate::new(501),
        ResponseTemplate::new(204),
        ResponseTemplate::new(400),
        ResponseTemplate::new(302).insert_header("Location", "/redirected"),
        ResponseTemplate::new(200).set_body_string(error_response("bad test-ddns-secret")),
        ResponseTemplate::new(200).set_body_string("<invalid>test-ddns-secret"),
    ] {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(response)
            .expect(1)
            .mount(&server)
            .await;
        update_command(&server, "home,next")
            .assert()
            .failure()
            .stderr(predicate::str::contains("test-ddns-secret").not());
    }
}

#[async_std::test]
async fn accepts_valid_xml_at_the_size_limit_and_rejects_one_more_byte() {
    let server = MockServer::start().await;
    let xml = success_response("1.2.3.4");
    let at_limit = format!("{xml}{}", " ".repeat(65_536 - xml.len()));
    assert_eq!(at_limit.len(), 65_536);

    Mock::given(query_param("host", "large"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{at_limit} ")))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(query_param("host", "exact"))
        .respond_with(ResponseTemplate::new(200).set_body_string(at_limit))
        .expect(1)
        .mount(&server)
        .await;

    update_command(&server, "exact").assert().success();
    update_command(&server, "large")
        .assert()
        .failure()
        .stderr(predicate::str::contains("Response too large"));
}

#[test]
fn help_never_contains_the_environment_password() {
    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .env("NAMECHEAP_DDNS_TOKEN", "secret-from-environment")
        .arg("--help")
        .assert()
        .success()
        .stdout(predicate::str::contains("secret-from-environment").not());
}

#[test]
fn a_truncated_response_replays_the_identical_assignment() {
    // Exercise EOF inside a chunk and between chunks.
    assert_recovers_from_truncation("ff\r\n<in");
    assert_recovers_from_truncation("3\r\n<in\r\n");
}

fn assert_recovers_from_truncation(chunk: &'static str) {
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::time::{Duration, Instant};

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/update", listener.local_addr().unwrap());
    listener.set_nonblocking(true).unwrap();
    let server = std::thread::spawn(move || {
        let mut requests = Vec::new();
        let xml = success_response("1.2.3.4");
        // Send a short fixed-length body, an incomplete chunked reply, then a valid one.
        let fixed = format!("Content-Length: {}\r\n\r\n{}", xml.len(), &xml[..20]);
        let short = format!("Transfer-Encoding: chunked\r\n\r\n{chunk}");
        let full = format!(
            "Transfer-Encoding: chunked\r\n\r\n{:x}\r\n{xml}\r\n0\r\n\r\n",
            xml.len()
        );
        for reply in [fixed, short, full] {
            let deadline = Instant::now() + Duration::from_secs(15);
            let mut stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            Instant::now() < deadline,
                            "received {} calls",
                            requests.len()
                        );
                        std::thread::sleep(Duration::from_millis(10));
                    }
                    Err(e) => panic!("accept failed: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut lines = BufReader::new(&stream).lines();
            requests.push(lines.next().unwrap().unwrap());
            for line in lines {
                if line.unwrap().is_empty() {
                    break;
                }
            }
            write!(stream, "HTTP/1.1 200 OK\r\nConnection: close\r\n{reply}").unwrap();
        }
        requests
    });

    Command::new(cargo::cargo_bin!("namecheap-ddns"))
        .args(["--api-url", &url, "-d", "example.com", "-s", "home"])
        .args(["--token", "test-token", "--ip", "1.2.3.4"])
        .assert()
        .success();
    let requests = server.join().unwrap();
    assert_eq!(requests[0], requests[1]);
    assert_eq!(requests[0], requests[2]);
}

#[async_std::test]
async fn respects_throttling_and_recovers_without_an_explicit_ip() {
    use std::sync::{Arc, Mutex};
    use std::time::{Duration, Instant};

    let server = MockServer::start().await;
    let arrivals = Arc::new(Mutex::new(Vec::new()));
    let observed = Arc::clone(&arrivals);
    Mock::given(method("GET"))
        .respond_with(move |_: &wiremock::Request| {
            let mut times = observed.lock().unwrap();
            times.push(Instant::now());
            match times.len() {
                1 => ResponseTemplate::new(429).insert_header("Retry-After", "2"),
                2 => ResponseTemplate::new(408),
                _ => ResponseTemplate::new(200).set_body_string(success_response("1.2.3.4")),
            }
        })
        .expect(3)
        .mount(&server)
        .await;

    update_command(&server, "home").assert().success();
    for request in server.received_requests().await.unwrap() {
        assert!(!request.url.query_pairs().any(|(key, _)| key == "ip"));
    }
    let times = arrivals.lock().unwrap();
    assert_eq!(times.len(), 3);
    assert!(times[1] - times[0] >= Duration::from_secs(2));
}

#[async_std::test]
async fn rejects_empty_passwords_before_contacting_the_provider() {
    let server = MockServer::start().await;
    update_command(&server, "home")
        .args(["--token", ""])
        .assert()
        .failure();
    update_command(&server, "home")
        .env("NAMECHEAP_DDNS_TOKEN", "")
        .assert()
        .failure();
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[async_std::test]
async fn a_provider_cannot_echo_an_encoded_secret_into_logs() {
    let server = MockServer::start().await;
    Mock::given(query_param("password", "fake+token"))
        .respond_with(
            ResponseTemplate::new(200).set_body_string(error_response("password=fake%2Btoken")),
        )
        .expect(1)
        .mount(&server)
        .await;
    update_command(&server, "home")
        .env("NAMECHEAP_DDNS_TOKEN", "fake+token")
        .assert()
        .failure()
        .stderr(predicate::str::contains("fake").not())
        .stdout(predicate::str::contains("fake").not());
}
