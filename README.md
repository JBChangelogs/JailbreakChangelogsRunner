<p align="center">
  <img src="https://assets.jailbreakchangelogs.com/assets/logos/JBCL_Long_Transparent.png" alt="Jailbreak Changelogs" width="520">
</p>

<p align="center">
  An endless runner game for Jailbreak Changelogs, with a monthly leaderboard for logged-in users.
</p>

<p align="center">
  <a href="https://runner.jailbreakchangelogs.com"><strong>Play</strong></a> •
  <a href="https://jailbreakchangelogs.com">Website</a> •
  <a href="https://github.com/JBChangelogs/JailbreakChangelogs">Main Repo</a>
</p>

<p align="center">
  <a href="https://discord.jailbreakchangelogs.com"><img alt="Discord" src="https://img.shields.io/discord/1286064050135896064?logo=discord&logoColor=white&label=Discord&color=4d3dff"></a>
</p>

<p align="center">
  <img src="runner.gif" alt="Jailbreak Runner gameplay" width="750">
</p>

---

> [!NOTE]
> This is a fan-made project operated by Jailbreak Changelogs LLC and is not affiliated with or endorsed by Badimo — the development team behind Roblox Jailbreak.

---

## How it works

Drive the car, jump cacti and tumbleweeds, and duck under UFOs. The game gets faster and denser the further you go, with no top speed.

Scores are saved under the user logged in on jailbreakchangelogs.com. The site's `jbcl_token` cookie is shared across subdomains, and the server checks it against `/v2/users/me`. The leaderboard shows each user's best score from the last 30 days, and older scores are deleted. Each run gets a one-time token, and the server rejects scores higher than a perfect run of that length could reach.

## Running Locally

Requires Rust. The page, font and images are built into the binary.

```sh
cargo run --release   # http://localhost:8080
cargo test
```

| Variable | Description |
|---|---|
| `PORT` | Port to listen on. Defaults to `8080`. |
| `DATA_DIR` | Where `scores.jsonl` is kept. Defaults to `data`. |

Logging in only works when served from a `*.jailbreakchangelogs.com` subdomain, and the site themes only load from one too. Locally, everyone plays as a guest.

### Endpoints

| Endpoint | Description |
|---|---|
| `GET /` | The game with the full leaderboard. |
| `GET /iframe` | Just the game, filling the frame. For embedding. |
| `POST /api/start` | Starts a run and returns its token. |
| `POST /api/score` | Saves `{ token, score }` for the logged-in user. Returns `401` for guests. |
| `GET /api/leaderboard` | Top 10 for the last 30 days: `{ leaderboard: [{ id, name, score, ts }] }`. |

## Embedding

```html
<iframe src="https://runner.jailbreakchangelogs.com/iframe?theme=dark" title="Jailbreak Runner" style="width:100%;height:220px;border:0"></iframe>
```

The game follows the site theme, the same way the app preview does:

| Method | Description |
|---|---|
| `?theme=<slug>` | A site theme, e.g. `dark`, `light`, `halloween`. |
| `?theme=<code>` or `?customTheme=<code>` | A custom theme share code, e.g. `DK32P5WE`. |
| `postMessage` | `iframe.contentWindow.postMessage({ type: 'jbcl-theme', theme, customTheme }, '*')` switches it live. |

## Deploying

```sh
docker build -t runner .
docker run -p 8080:8080 -v ./data:/data runner
```

Production deploys through Komodo from [`komodo/compose.yaml`](komodo/compose.yaml) on every push to `main`, serving `127.0.0.1:8141` and keeping scores in `/opt/jbcl/runner/data`.

---

## Acknowledgements

- [Jakobiis](https://github.com/Jakobiis/) — Co-founder, Lead Back-end Developer & API Architect
- [Jalenzz16](https://github.com/Jalenzzz) — Co-founder & Lead Front-end Developer
