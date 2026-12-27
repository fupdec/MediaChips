# MediaChips on Docker / NAS

One container. Open it in a browser on this computer, a phone, or another PC.

## Start

```bash
docker compose up -d
```

Open **http://localhost:12321** and set a password. That password is required for every later visit, including phones.

No clone is required if you only want to run the published image:

```bash
docker run -d --name mediachips --restart unless-stopped \
  -p 12321:12321 \
  -v "$PWD/docker-data:/data" \
  -v "/path/to/videos:/media/videos:ro" \
  vinsdoe/mediachips:latest
```

Images: `vinsdoe/mediachips:latest` (Docker Hub) or `ghcr.io/fupdec/mediachips:latest`. Architectures: `linux/amd64`, `linux/arm64`.

To rebuild from this repo: in `docker-compose.yml` uncomment `build: .`, set `image: mediachips:local`, then `docker compose up -d --build`.

## Add media

The container only sees folders you mount. In **Add media**, pick a chip or paste the **in-container** path:

| Host folder | Path to use in MediaChips |
|-------------|---------------------------|
| `/Users/you/Movies` | `/media/movies` |
| `/volume1/video` | `/media/video` |
| `D:\Videos` | `/media/videos` |

Do not paste Mac/Windows host paths (`/Users/...`, `D:\...`).

Edit `docker-compose.yml`, uncomment a volume line, put your folder on the left, then:

```bash
docker compose up -d
```

## Synology / NAS

1. Install **Container Manager**.
2. Create `/volume1/docker/mediachips/data` (or keep the path from the compose file).
3. Copy [`docker-compose.synology.yml`](./docker-compose.synology.yml) into a Project and edit the media folders.
4. Start it and open `http://NAS-IP:12321`. Set a password on that first page.

If files fail to write, set `PUID` / `PGID` to the NAS user that owns the folders (`id` over SSH).

## Phone

On the same Wi‑Fi, open `http://NAS-or-PC-IP:12321`, log in, then use the browser menu **Add to Home Screen**. Keep ffmpeg transcoding on for phones (it is on in the image).

## Update

```bash
docker compose pull
docker compose up -d
```

Library data stays in `./docker-data` (or `/volume1/docker/mediachips/data` on Synology). Back that folder up. Media files are your own folders — back them up separately.

## Forgot the password

```bash
docker exec mediachips touch /data/RESET_PASSWORD
```

Then press **Log in** with an empty password. Set a new one in Settings.

## Optional extras

| Variable | When you need it |
|----------|------------------|
| `MEDIA_CHIPS_PUBLIC_HOST` | Share link shows a Docker `172.x` address — set this to the LAN IP |
| `MEDIA_CHIPS_ALLOWED_HOSTS` | Reverse-proxy domain, e.g. `media.example.com` |
| `MEDIA_CHIPS_TRUST_PROXY=1` | HTTPS reverse proxy in front of the container |
| `TZ` | Date filters; default is UTC |
| `PUID` / `PGID` | Permission errors on NAS mounts |

Cloud sign-in (Google Drive, OneDrive, Dropbox) works without a public address: create your own OAuth client, press **Connect**, then paste the return URL if the browser lands on `127.0.0.1`. Details: [docs/cloud-oauth-release.md](./docs/cloud-oauth-release.md).

Internet exposure: put HTTPS in front, keep the password on, do not publish port 12321 to the open internet. See [docs/security-and-privacy.md](./docs/security-and-privacy.md).

## Troubleshooting

| What you see | What to do |
|--------------|------------|
| `File not found` when adding | Mount the host folder and use `/media/...` |
| Share link shows `172.x.x.x` | Set `MEDIA_CHIPS_PUBLIC_HOST` to the LAN IP |
| Permission denied | Match `PUID`/`PGID` to the folder owner |
| Page asks for a password | Normal after the first visit |
