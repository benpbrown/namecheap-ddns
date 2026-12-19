# Namecheap DDNS

[![CI](https://github.com/benpbrown/namecheap-ddns/actions/workflows/continuous-integration-workflow.yml/badge.svg)](https://github.com/benpbrown/namecheap-ddns/actions/workflows/continuous-integration-workflow.yml)

A one-shot updater for Namecheap A + Dynamic DNS records. This fork of
[nickjer/namecheap-ddns](https://github.com/nickjer/namecheap-ddns) adds bounded
retries and native Windows builds.

## Installation

Choose the latest successful
[push to master](https://github.com/benpbrown/namecheap-ddns/actions/workflows/continuous-integration-workflow.yml?query=branch%3Amaster+event%3Apush)
and download the artifact for your platform. Only run builds from a trusted
commit. Pull requests can contain unreviewed code.
For Windows x64, unzip `namecheap-ddns-x86_64-pc-windows-msvc` and run
`.\namecheap-ddns.exe --version` from that folder in PowerShell. On Linux or
macOS, restore the executable bit
with `chmod +x namecheap-ddns` after unzipping. To build this fork from a checkout,
run `cargo install --locked --path .`.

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
Without `--ip`, [Namecheap](https://www.namecheap.com/support/knowledgebase/article.aspx/29/11/how-to-dynamically-update-the-hosts-ip-with-an-https-request/)
uses the source address of each request. Specify `--ip` to pin the same address
even if your outgoing route changes. Use one writer per record.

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

Check the help (`--help`) for details on using this tool:

```text
Updates the A + Dynamic DNS records for Namecheap

Usage: namecheap-ddns [OPTIONS] --domain <DOMAIN> --subdomain <SUBDOMAIN> --token <TOKEN>

Options:
  -d, --domain <DOMAIN>        The domain with subdomains [env: NAMECHEAP_DDNS_DOMAIN=]
  -s, --subdomain <SUBDOMAIN>  The subdomain to update [env: NAMECHEAP_DDNS_SUBDOMAIN=]
  -i, --ip <IP>                The ip address to set on the subdomains (if blank the ip used to
                               make this request will be used) [env: NAMECHEAP_DDNS_IP=]
  -t, --token <TOKEN>          The secret token [env: NAMECHEAP_DDNS_TOKEN]
      --api-url <API_URL>      The API URL [env: NAMECHEAP_DDNS_API_URL=]
                               [default: https://dynamicdns.park-your-domain.com/update]
  -h, --help                   Print help
  -V, --version                Print version
```

Set `NAMECHEAP_DDNS_TOKEN` to the Dynamic DNS Password from Namecheap's Advanced DNS control panel.

> *Tip:* This is not your Namecheap login password.

### Examples

I want to update the host `host1.example.com` with my current public facing ip
address:

```console
$ NAMECHEAP_DDNS_TOKEN=... namecheap-ddns -d example.com -s host1
host1.example.com IP address updated to: 123.123.123.123
```

I want to update multiple subdomains (`host1`, `host2`, and `host3`) with a
given ip address:

```console
$ NAMECHEAP_DDNS_TOKEN=... namecheap-ddns \
>     -d example.com \
>     -s host1 -s host2 -s host3 \
>     -i 123.123.123.123
host1.example.com IP address updated to: 123.123.123.123
host2.example.com IP address updated to: 123.123.123.123
host3.example.com IP address updated to: 123.123.123.123
```

I want to use an environment variable file:

```console
$ cat .env
export NAMECHEAP_DDNS_TOKEN=...
export NAMECHEAP_DDNS_DOMAIN=example.com
export NAMECHEAP_DDNS_SUBDOMAIN=host1,host2
export NAMECHEAP_DDNS_IP=123.123.123.123
$ source .env
$ namecheap-ddns
host1.example.com IP address updated to: 123.123.123.123
```

## Linux - systemd

If you want to set this up as a service you will need to create a service file
and corresponding timer.

1. Create the service itself that updates your subdomains:

   ```desktop
   # /etc/systemd/system/ddns-update.service

   [Unit]
   Description=Update DDNS records for Namecheap
   After=network-online.target

   [Service]
   Type=simple
   Environment=NAMECHEAP_DDNS_TOKEN=<TOKEN>
   Environment=NAMECHEAP_DDNS_DOMAIN=<DOMAIN>
   Environment=NAMECHEAP_DDNS_SUBDOMAIN=<SUBDOMAIN>
   ExecStart=/path/to/namecheap-ddns
   User=<USER>

   [Install]
   WantedBy=default.target
   ```

   Be sure to fill in the correct path to your binary as well as the
   environment variables.

2. Note that the super secret token is in this file, so we should set
   restrictive permissions:

   ```shell
   sudo chmod 600 /etc/systemd/system/ddns-update.service
   ```

3. Create the timer that runs this service:

   ```desktop
   # /etc/systemd/system/ddns-update.timer

   [Unit]
   Description=Run DDNS update every 15 minutes
   Requires=ddns-update.service

   [Timer]
   Unit=ddns-update.service
   OnUnitInactiveSec=15m
   AccuracySec=1s

   [Install]
   WantedBy=timers.target
   ```

4. Now we reload the daemon with the new services and start them:

   ```shell
   sudo systemctl daemon-reload
   sudo systemctl enable --now ddns-update.timer
   ```

   The `enable` flag ensures the timer starts automatically on boot, and
   `--now` starts it immediately.

You can view the logs from the service with the following command:

```shell
sudo journalctl -u ddns-update.service
```
