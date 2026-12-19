# Namecheap DDNS

[![CI](https://github.com/benpbrown/namecheap-ddns/actions/workflows/continuous-integration-workflow.yml/badge.svg)](https://github.com/benpbrown/namecheap-ddns/actions/workflows/continuous-integration-workflow.yml)

A one-shot updater for Namecheap A + Dynamic DNS records. This fork of
[nickjer/namecheap-ddns](https://github.com/nickjer/namecheap-ddns) adds bounded
retries and native Windows builds.

## Download the latest build

1. Sign in to GitHub and open [successful builds of `master`](https://github.com/benpbrown/namecheap-ddns/actions/workflows/continuous-integration-workflow.yml?query=branch%3Amaster+event%3Apush+status%3Asuccess).
2. Click the **first run**. Scroll down to **Artifacts** and click the name
   for your platform to download the ZIP. These builds expire. Only tagged
   versions appear under Releases.

| Platform | Artifact |
| --- | --- |
| **Windows x64** | `namecheap-ddns-x86_64-pc-windows-msvc` |
| macOS, Apple silicon | `namecheap-ddns-aarch64-apple-darwin` |
| macOS, Intel | `namecheap-ddns-x86_64-apple-darwin` |
| Linux x64, glibc | `namecheap-ddns-x86_64-unknown-linux-gnu` |
| Linux x64, musl (Alpine) | `namecheap-ddns-x86_64-unknown-linux-musl` |
| Linux ARM64, glibc | `namecheap-ddns-aarch64-unknown-linux-gnu` |

Extract the ZIP. On **Windows**, open PowerShell in the extracted folder and
run `.\namecheap-ddns.exe --version`. On **macOS or Linux**, run
`chmod +x namecheap-ddns` and then `./namecheap-ddns --version`.
Neither command needs a token or changes DNS.

To build from source, run `cargo install --locked --path .` in a checkout.

### Windows PowerShell

From the extracted folder, run `.\namecheap-ddns.exe --help` to see the
options. This command needs no token and makes no DNS changes.

To update a record, set `NAMECHEAP_DDNS_TOKEN` in your environment to the
Dynamic DNS password for the domain. Replace the example domain and host
before running the command.

```powershell
.\namecheap-ddns.exe --domain example.com --subdomain home
```

For a scheduled task, use the full path to the executable and make the token
available to the account that runs the task. Keep the password out of the
task arguments.

## Scheduling and retries

Run the command on the network whose public IPv4 address you want to publish.
If both `--ip` and `NAMECHEAP_DDNS_IP` are unset, [Namecheap](https://www.namecheap.com/support/knowledgebase/article.aspx/29/11/how-to-dynamically-update-the-hosts-ip-with-an-https-request/)
uses the source address of each request. Specify `--ip` to pin the same address
even if your outgoing route changes. Use one writer per record.

The CLI checks for empty names, whitespace, duplicate hosts and invalid IPv4
addresses before the first request. It exits with an error if the provider
returns a different address from the one you requested.

Each invocation updates the requested hosts in order, even if DNS is unchanged.
Use Windows Task Scheduler, a systemd timer, or launchd for periodic execution.
For example, schedule the executable every 15 minutes on Windows, provide the
environment variables below to the scheduled account, and select **Do not start
a new instance** if a run is still active. Disable additional immediate retries
in the scheduler.

* Each host gets up to three attempts, each with a 10-second request timeout.
  A timeout can mean the update succeeded but the reply was lost. Repeating
  the same assignment is safe for a single writer. Earlier hosts are never
  replayed by the retry loop. Some operating systems do not distinguish
  temporary DNS lookup errors from a missing host. Both can exhaust the same
  limited retry budget.
* Connection interruptions, lookup failures, timeouts, truncated bodies,
  and HTTP 408, 429, 500, 502, 503 or 504 trigger randomized backoff.
  The first retry waits 0–1 second and the second waits 0–2 seconds.
  A valid `Retry-After` in seconds or HTTP-date format is a minimum delay
  before that jitter. If the server asks for more than 10 seconds, the command
  fails immediately and leaves recovery to a later scheduled run.
* Redirects, invalid XML, and Namecheap errors such as invalid credentials
  fail without retry. The first unrecovered failure stops the batch with a
  nonzero exit code. Diagnostics go to stderr.

The policy follows [Google SRE's guidance on retries](https://sre.google/sre-book/addressing-cascading-failures/#retries)
and the discussion of idempotence in *Designing Data-Intensive Applications*
(first edition, chapter 11).

## Usage

Run `namecheap-ddns --help` for all options. Set `NAMECHEAP_DDNS_TOKEN` to
the **Dynamic DNS Password** from Namecheap’s Advanced DNS panel. Keep it
out of command history, scripts and version control.

| Option | Environment variable | Value |
| --- | --- | --- |
| `-d`, `--domain` | `NAMECHEAP_DDNS_DOMAIN` | Domain as shown in your Namecheap account |
| `-s`, `--subdomain` | `NAMECHEAP_DDNS_SUBDOMAIN` | One host or a comma-separated list. Use `@` for the root or `*` for a wildcard. |
| `-i`, `--ip` | `NAMECHEAP_DDNS_IP` | Optional IPv4 address |
| `-t`, `--token` | `NAMECHEAP_DDNS_TOKEN` | Dynamic DNS password. Prefer the environment variable. |
| `--api-url` | `NAMECHEAP_DDNS_API_URL` | Optional override for the Namecheap endpoint |

Only override the endpoint if you trust it with your password. It must use
HTTPS and have no embedded credentials, query or fragment. For local tests,
HTTP is allowed on loopback IP addresses such as `127.0.0.1` and `[::1]`.

### Examples

Update `home.example.com` using your public IPv4 address.

```console
$ namecheap-ddns -d example.com -s home
home.example.com IP address updated to: 192.0.2.1
```

Set two hosts to a specific address.

```console
$ namecheap-ddns -d example.com -s home -s office -i 192.0.2.2
home.example.com IP address updated to: 192.0.2.2
office.example.com IP address updated to: 192.0.2.2
```

To reuse these settings in a shell, save the following exports in a private file
outside your checkout, such as `~/.namecheap-ddns.env`. Set its permissions to
`600` before adding the password. Run `source ~/.namecheap-ddns.env` in Bash,
then run `namecheap-ddns`.

```sh
export NAMECHEAP_DDNS_TOKEN=...
export NAMECHEAP_DDNS_DOMAIN=example.com
export NAMECHEAP_DDNS_SUBDOMAIN=home,office
export NAMECHEAP_DDNS_IP=192.0.2.2
```

## Linux with systemd

1. Create a root-only settings file or edit the existing one.

   ```shell
   sudo touch /etc/namecheap-ddns.env
   sudo chown root:root /etc/namecheap-ddns.env
   sudo chmod 600 /etc/namecheap-ddns.env
   sudoedit /etc/namecheap-ddns.env
   ```

   Replace the sample values with your settings. Leave out `export`.

   ```ini
   NAMECHEAP_DDNS_TOKEN=...
   NAMECHEAP_DDNS_DOMAIN=example.com
   NAMECHEAP_DDNS_SUBDOMAIN=home,office
   ```

2. Save this service as `/etc/systemd/system/ddns-update.service`.
   Adjust the binary path. systemd runs the service under a temporary
   account and passes the password through its environment.

   ```ini
   [Unit]
   Description=Update DDNS records for Namecheap
   Wants=network-online.target
   After=network-online.target

   [Service]
   Type=oneshot
   EnvironmentFile=/etc/namecheap-ddns.env
   ExecStart=/usr/local/bin/namecheap-ddns
   DynamicUser=yes
   ```

3. Save the timer as `/etc/systemd/system/ddns-update.timer`.

   ```ini
   [Unit]
   Description=Run DDNS update every 15 minutes

   [Timer]
   OnActiveSec=1s
   OnUnitInactiveSec=15m

   [Install]
   WantedBy=timers.target
   ```

4. Start the timer and check the logs.

   ```shell
   sudo systemctl daemon-reload
   sudo systemctl enable --now ddns-update.timer
   sudo journalctl -u ddns-update.service
   ```
