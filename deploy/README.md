# Deploying to a Linux server

Every push to `main` (production) or `dev` (development) runs CI, then [the deploy workflow](../.github/workflows/deploy.yml)
builds the release binary and frontend assets on GitHub, uploads them over SSH to `releases/<commit>` and runs
[activate.sh](activate.sh). That script links the shared `.env` and `storage`, runs migrations, points the
`current` symlink at the new release and restarts the app and Reverb. If a migration fails, the old release
stays live.

The server needs no Rust, PHP or Node: the app is one binary that serves HTTP itself, and Apache proxies to it.

## Choosing ports

The app listens on `SERVER_PORT` and Reverb on `REVERB_SERVER_PORT`, both set in `shared/.env`. Use any free
ports; these steps use **8001** for the app and **8081** for Reverb, since 8000 is taken and Laravel2's Reverb
uses 8080. Apache must proxy to the same ports, so when you change one, change [apache.conf](apache.conf) too.

## One-time server setup

Commands assume Ubuntu 24.04 or Debian 13 (the binary is built on Ubuntu 24.04 and needs its glibc or newer),
a user called `deploy` and the app in `/srv/quadtrack`.

1. **Packages:** Apache 2.4.47 or newer and MariaDB.

2. **Deploy user:** create `deploy` and add the public half of a new SSH key pair to
   `/home/deploy/.ssh/authorized_keys`. The private half goes to GitHub (step 8).

3. **Folders:** `mkdir -p /srv/quadtrack/shared && chown -R deploy:deploy /srv/quadtrack`

4. **Database:** create a database and a user for it in MariaDB:
   ```sql
   CREATE DATABASE quadtrack_rust;
   CREATE USER 'quadtrack'@'localhost' IDENTIFIED BY 'password';
   GRANT ALL ON quadtrack_rust.* TO 'quadtrack'@'localhost';
   ```

5. **Settings:** copy `.env.example` to `/srv/quadtrack/shared/.env` and change at least:
   - `APP_ENV=production`, `APP_DEBUG=false`, `APP_URL=https://your-domain`
   - `APP_KEY`: generate one with `echo "base64:$(openssl rand -base64 32)"`
   - `SERVER_HOST=127.0.0.1`, `SERVER_PORT=8001`: only Apache talks to the app
   - `DB_DATABASE`, `DB_USERNAME`, `DB_PASSWORD` from step 4 (`DB_HOST=127.0.0.1` is right)
   - `REVERB_APP_ID`, `REVERB_APP_KEY`, `REVERB_APP_SECRET`: any random strings
   - `REVERB_SERVER_HOST=127.0.0.1`, `REVERB_SERVER_PORT=8081`: where Reverb listens
   - `REVERB_HOST=127.0.0.1`, `REVERB_PORT=8081`, `REVERB_SCHEME=http`: the app sends updates straight to
     Reverb on the server. Browsers use the `VITE_REVERB_*` values from step 8 instead.
   - `BROADCAST_CONNECTION=reverb`
   - `LOG_LEVEL=warning`

6. **systemd:** copy [app.service](app.service) to `/etc/systemd/system/quadtrack.service` and
   [reverb.service](reverb.service) to `/etc/systemd/system/quadtrack-reverb.service`, then
   `systemctl daemon-reload && systemctl enable quadtrack quadtrack-reverb`. They start after the first deploy.

   Each deploy restarts both. Let `deploy` do that without a password: run `visudo -f /etc/sudoers.d/deploy`
   and add
   ```
   deploy ALL=(root) NOPASSWD: /usr/bin/systemctl restart quadtrack quadtrack-reverb
   ```

7. **Apache:**
   ```sh
   a2enmod proxy proxy_http proxy_wstunnel headers
   # Copy deploy/apache.conf from this repo to /etc/apache2/sites-available/quadtrack.conf
   # and change the domain (and ports, if you didn't use 8001 and 8081) in it, then:
   a2ensite quadtrack
   systemctl reload apache2
   certbot --apache -d your-domain --redirect --hsts
   ```
   [apache.conf](apache.conf) proxies the site to the app and websockets on `/app/` to Reverb.

8. **GitHub:** under Settings > Secrets and variables > Actions, add:

   | Kind | Name | Value |
   |---|---|---|
   | Secret | `DEPLOY_SSH_KEY` | the private key from step 2 |
   | Secret | `DEPLOY_KNOWN_HOSTS` | output of `ssh-keyscan your-server`, run from a machine you trust |
   | Variable | `DEPLOY_HOST` | the server's hostname or IP |
   | Variable | `DEPLOY_USER` | `deploy` |
   | Variable | `DEPLOY_PATH` | `/srv/quadtrack` |
   | Variable | `DEPLOY_PORT` | only if SSH isn't on port 22 |
   | Variable | `VITE_APP_NAME` | the app's name |
   | Variable | `VITE_REVERB_APP_KEY` | same as `REVERB_APP_KEY` |
   | Variable | `VITE_REVERB_HOST` | your domain |

9. **First deploy:** push to `main` and wait for the workflow to finish. Check it with
   `systemctl status quadtrack quadtrack-reverb` and `curl -H 'Host: your-domain' http://127.0.0.1:8001/up`.

## Development site

Pushes to `dev` deploy the same way, with the settings of the `development` GitHub environment. Set it up like
production, with its own folder, database, domain and ports so it can't touch the live site. These steps assume
`/srv/quadtrack-dev`, app port 8002 and Reverb port 8083 on the same server. The systemd units are named after
the folder, so dev's are `quadtrack-dev` and `quadtrack-dev-reverb`.

1. Folders, database and settings: repeat steps 3 to 5 with `/srv/quadtrack-dev`, a new database, and in
   `shared/.env` the dev `APP_URL`, `SERVER_PORT=8002`, `REVERB_SERVER_PORT=8083` and `REVERB_PORT=8083`.
2. systemd: copies of both units as `quadtrack-dev.service` and `quadtrack-dev-reverb.service` with the
   `/srv/quadtrack-dev` paths, and a second sudo rule:
   ```
   deploy ALL=(root) NOPASSWD: /usr/bin/systemctl restart quadtrack-dev quadtrack-dev-reverb
   ```
3. Apache: a second site from [apache.conf](apache.conf) with the dev domain, ports 8002 and 8083 and its own
   log names. Run `certbot --apache -d <dev domain> --redirect --hsts`.
4. GitHub: under Settings > Environments, create `development` and add these variables. Anything left out
   falls back to the repository's production values.

   | Name | Value |
   |---|---|
   | `DEPLOY_ENVIRONMENT` | `development`; the workflow refuses to deploy `dev` without it |
   | `DEPLOY_PATH` | `/srv/quadtrack-dev` |
   | `VITE_APP_NAME` | e.g. the app's name with "(dev)" |
   | `VITE_REVERB_APP_KEY` | the dev `REVERB_APP_KEY` |
   | `VITE_REVERB_HOST` | the dev domain |

   Add `DEPLOY_HOST`, `DEPLOY_USER` and the SSH secrets too if dev is on another server.

## Day to day

- **Changing `shared/.env`:** takes effect after `sudo systemctl restart quadtrack quadtrack-reverb`
  (or the next deploy). Changing a port also needs the Apache site updated and `systemctl reload apache2`.
- **HTTPS only:** a server set up before `--hsts` was added to step 7 gets it with
  `certbot enhance --cert-name your-domain --redirect --hsts`. Session cookies are marked secure
  whenever `APP_URL` starts with `https://`.
- **Logs:** `journalctl -u quadtrack` and `journalctl -u quadtrack-reverb`; Apache's in
  `/var/log/apache2/quadtrack-error.log`.
- **Roll back:** as `deploy`, run
  ```sh
  ln -sfn /srv/quadtrack/releases/<older-commit> /srv/quadtrack/current
  sudo systemctl restart quadtrack quadtrack-reverb
  ```
  This doesn't undo migrations.
- **Backups:** nothing backs up the database or `shared/storage` (uploaded logos) for you.
