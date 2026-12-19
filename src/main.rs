mod retry;

use anyhow::{Context, Result, anyhow, ensure};
use clap::Parser;
use quick_xml::de::Deserializer;
use serde::Deserialize;
use std::collections::HashSet;
use std::net::Ipv4Addr;
use url::{Host, Url};

const API_URL: &str = "https://dynamicdns.park-your-domain.com/update";

#[derive(Debug, Deserialize)]
struct ErrorList {
    #[serde(rename = "$value", default)]
    errors: Vec<String>,
}

#[derive(Deserialize)]
enum Envelope {
    #[serde(rename = "interface-response")]
    Update(Response),
}

#[derive(Debug, Deserialize)]
struct Response {
    #[serde(rename = "Command")]
    command: String,

    #[serde(rename = "Done")]
    done: bool,

    #[serde(rename = "IP")]
    ip: Option<String>,

    #[serde(rename = "ErrCount")]
    err_count: u32,

    #[serde(rename = "errors")]
    error_list: ErrorList,
}

impl Response {
    fn parse(xml: &str) -> Result<Self> {
        let mut reader = Deserializer::from_str(xml.trim());
        let Envelope::Update(response) = Envelope::deserialize(&mut reader)
            .map_err(|_| anyhow!("Failed to parse API response"))?;
        ensure!(reader.is_empty(), "Unexpected data after API response");
        ensure!(response.command == "SETDNSHOST", "Unexpected API command");
        Ok(response)
    }

    fn success(&self) -> bool {
        self.done && self.err_count == 0 && self.error_list.errors.is_empty()
    }

    fn error(&self) -> Option<&str> {
        self.error_list.errors.first().map(String::as_str)
    }
}

#[derive(Parser)]
#[clap(author, version, about, long_about = None)]
struct Cli {
    /// The root domain (e.g., example.com)
    #[clap(short, long, env = "NAMECHEAP_DDNS_DOMAIN")]
    domain: String,

    /// The subdomain to update
    #[clap(
        short,
        long,
        env = "NAMECHEAP_DDNS_SUBDOMAIN",
        required = true,
        use_value_delimiter = true
    )]
    subdomain: Vec<String>,

    /// IPv4 address to publish (default: request source address)
    #[clap(short, long, env = "NAMECHEAP_DDNS_IP")]
    ip: Option<Ipv4Addr>,

    /// The secret token
    #[clap(
        short,
        long,
        env = "NAMECHEAP_DDNS_TOKEN",
        hide_env_values = true,
        value_parser = clap::builder::NonEmptyStringValueParser::new()
    )]
    token: String,

    /// Trusted HTTPS endpoint (HTTP allowed on loopback IPs)
    #[clap(
        long,
        env = "NAMECHEAP_DDNS_API_URL",
        default_value = API_URL,
        hide_env_values = true
    )]
    api_url: String,
}

fn checked_endpoint(value: &str) -> Result<Url> {
    let url = Url::parse(value).context("Invalid API URL")?;
    let loopback = match url.host() {
        Some(Host::Ipv4(ip)) => ip.is_loopback(),
        Some(Host::Ipv6(ip)) => ip.is_loopback(),
        _ => false,
    };
    ensure!(
        url.scheme() == "https" || (url.scheme() == "http" && loopback),
        "API URL requires HTTPS except on loopback IPs"
    );
    ensure!(
        url.username().is_empty()
            && url.password().is_none()
            && url.query().is_none()
            && url.fragment().is_none(),
        "API URL must not include credentials, a query or a fragment"
    );
    Ok(url)
}

fn validate_records(cli: &Cli) -> Result<()> {
    // Validate the whole batch before making the first change.
    let valid =
        |name: &str| !name.is_empty() && !name.chars().any(|c| c.is_whitespace() || c.is_control());
    ensure!(valid(&cli.domain), "Invalid domain");
    let mut seen = HashSet::new();
    for host in &cli.subdomain {
        ensure!(valid(host), "Invalid subdomain");
        ensure!(
            seen.insert(host.to_ascii_lowercase()),
            "Duplicate subdomain"
        );
    }
    Ok(())
}

fn update(client: &ureq::Agent, cli: &Cli, endpoint: &Url, subdomain: &str) -> Result<()> {
    let domain = &cli.domain;
    let mut url = endpoint.clone();
    url.query_pairs_mut()
        .append_pair("domain", domain)
        .append_pair("host", subdomain)
        .append_pair("password", &cli.token);
    if let Some(ip) = cli.ip {
        url.query_pairs_mut().append_pair("ip", &ip.to_string());
    }

    let xml = retry::fetch(client, &url)?;
    let body = Response::parse(&xml)?;

    if body.success() {
        let ip = body
            .ip
            .ok_or_else(|| anyhow!("Missing IP address in response"))?
            .parse::<Ipv4Addr>()
            .context("Invalid IPv4 address in response")?;
        ensure!(
            cli.ip.is_none_or(|requested| requested == ip),
            "Returned IP address differs from the requested IP"
        );
        println!("{subdomain}.{domain} IP address updated to: {ip}");
        Ok(())
    } else {
        // Never log untrusted provider text. It may contain an encoded query.
        let message = match body.error() {
            Some("Passwords do not match") => "Passwords do not match",
            Some(_) => "Namecheap rejected the update",
            None if !body.done => "Namecheap did not complete the update",
            None => "Failed with unknown error",
        };
        Err(anyhow!("{message}"))
    }
}

fn main() -> Result<()> {
    let cli = Cli::parse();
    validate_records(&cli)?;
    let endpoint = checked_endpoint(&cli.api_url)?;

    let client = retry::client();
    for subdomain in &cli.subdomain {
        update(&client, &cli, &endpoint, subdomain)
            .with_context(|| format!("Failed to update {subdomain}.{}", cli.domain))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn response_success_when_no_errors() {
        let response = Response {
            command: "SETDNSHOST".into(),
            done: true,
            ip: Some("1.2.3.4".to_string()),
            err_count: 0,
            error_list: ErrorList { errors: vec![] },
        };
        assert!(response.success());
    }

    #[test]
    fn response_not_success_when_errors() {
        let response = Response {
            command: "SETDNSHOST".into(),
            done: true,
            ip: None,
            err_count: 1,
            error_list: ErrorList {
                errors: vec!["Some error".to_string()],
            },
        };
        assert!(!response.success());
    }

    #[test]
    fn response_error_returns_first_error() {
        let response = Response {
            command: "SETDNSHOST".into(),
            done: true,
            ip: None,
            err_count: 2,
            error_list: ErrorList {
                errors: vec!["First error".to_string(), "Second error".to_string()],
            },
        };
        assert_eq!(response.error(), Some("First error"));
    }

    #[test]
    fn response_error_returns_none_when_empty() {
        let response = Response {
            command: "SETDNSHOST".into(),
            done: true,
            ip: None,
            err_count: 0,
            error_list: ErrorList { errors: vec![] },
        };
        assert_eq!(response.error(), None);
    }

    #[test]
    fn parse_success_response() {
        let xml = r#"
            <?xml version="1.0" encoding="utf-16"?>
            <interface-response>
                <Command>SETDNSHOST</Command>
                <Language>eng</Language>
                <IP>1.2.3.4</IP>
                <ErrCount>0</ErrCount>
                <errors />
                <ResponseCount>0</ResponseCount>
                <responses />
                <Done>true</Done>
                <debug><![CDATA[]]></debug>
            </interface-response>
        "#;

        let response = Response::parse(xml).unwrap();
        assert!(response.success());
        assert_eq!(response.ip, Some("1.2.3.4".to_string()));
        assert_eq!(response.error(), None);
    }

    #[test]
    fn parse_error_response() {
        let xml = r#"
            <?xml version="1.0" encoding="utf-16"?>
            <interface-response>
                <Command>SETDNSHOST</Command>
                <Language>eng</Language>
                <ErrCount>1</ErrCount>
                <errors>
                    <Err1>Passwords do not match</Err1>
                </errors>
                <ResponseCount>1</ResponseCount>
                <responses>
                    <response>
                        <Description>Passwords do not match</Description>
                        <ResponseNumber>304156</ResponseNumber>
                        <ResponseString>Validation error; invalid ; password</ResponseString>
                    </response>
                </responses>
                <Done>true</Done>
                <debug><![CDATA[]]></debug>
            </interface-response>
        "#;

        let response = Response::parse(xml).unwrap();
        assert!(!response.success());
        assert_eq!(response.ip, None);
        assert_eq!(response.error(), Some("Passwords do not match"));
    }
}
