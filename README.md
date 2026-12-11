# Skinfony

A fast Rust Minecraft skin API. Give it a username or UUID and get transparent 3D head, bust, and full-body PNGs. Missing players fall back to Steve.

## Endpoints

`{player}` accepts a Minecraft username or UUID.

| Method | Endpoint | Description |
| --- | --- | --- |
| GET | `/` | Interactive playground |
| GET | `/api` | JSON endpoint and parameter metadata |
| GET | `/health` | Health and Redis status |
| GET | `/v1/skins/{player}` | Profile JSON |
| GET | `/v1/skins/{player}/head` | 3D head |
| GET | `/v1/skins/{player}/bust` | 3D bust |
| GET | `/v1/skins/{player}/full` | 3D full body |
| GET | `/v1/skins/{player}/fullbody` | Alias for `/full` |

## Parameters

All render endpoints accept:

| Parameter | Default | Description |
| --- | --- | --- |
| `size` | `512` | Output width, `8` to `1024`. Head and bust are square. Full height is `round(size * 869 / 512)`. |
| `overlay` | `true` | Include hat, jacket, sleeve, and pants layers. |
| `shading` | `true` | Apply face lighting and ambient shading. |
| `cape` | `false` | Render the player's cape. Bust and full only. |
| `x` | `0` | Rotate the view around the X axis, `0` to `360` degrees. |
| `y` | `0` | Rotate the view around the Y axis, `0` to `360` degrees. |

`/`, `/health`, and profile endpoints have no query parameters.

## Render examples

### Head

```text
GET /v1/skins/LoveDeyo/head?size=512&overlay=true&shading=true&x=0&y=0
```

<img src="docs/examples/head.png" width="160" alt="3D head">

Parameters: `size`, `overlay`, `shading`, `x`, `y`.

### Bust

```text
GET /v1/skins/LoveDeyo/bust?size=512&overlay=true&shading=true&cape=false&x=0&y=0
```

<img src="docs/examples/bust.png" width="160" alt="3D bust">

Parameters: `size`, `overlay`, `shading`, `cape`, `x`, `y`.

### Full body

```text
GET /v1/skins/LoveDeyo/full?size=512&overlay=true&shading=true&cape=false&x=0&y=0
GET /v1/skins/LoveDeyo/fullbody
```

<img src="docs/examples/full.png" width="160" alt="3D full body">

Parameters: `size`, `overlay`, `shading`, `cape`, `x`, `y`.

### Full body with cape

```text
GET /v1/skins/LoveDeyo/full?cape=true
```

<img src="docs/examples/full-cape.png" width="160" alt="3D full body with cape">

Capes are hidden by default. Add `cape=true` to show one.

### Rotation

```text
GET /v1/skins/LoveDeyo/full?x=20&y=180
GET /v1/skins/LoveDeyo/full?cape=true&x=20&y=180
```

<img src="docs/examples/full-rotated.png" width="160" alt="Rotated 3D full body">

`x` and `y` rotate the view from `0` to `360` degrees on each axis.

### Steve fallback

```text
GET /v1/skins/ZZZZZZZZZZZZZZZZ/full
```

<img src="docs/examples/steve-full.png" width="160" alt="Steve fallback">

Unknown players, missing textures, and upstream failures still return `200` with a Steve render.

### Profile

```text
GET /v1/skins/LoveDeyo
```

```json
{
  "id": "a36a4855-b54c-4ce5-9725-896c9cca315f",
  "name": "LoveDeyo",
  "model": "slim",
  "skinUrl": "https://textures.minecraft.net/texture/...",
  "capeUrl": "https://textures.minecraft.net/texture/...",
  "timestamp": 1796983267248,
  "fallback": false,
  "fallbackReason": null
}
```

### Health

```text
GET /health
```

```json
{
  "status": "ok",
  "version": "0.1.0",
  "uptimeSeconds": 42,
  "redis": {
    "enabled": true,
    "available": true
  }
}
```

## Self-host

### Docker

```bash
docker compose up --build
```

Open `http://localhost:8080/` to use the playground.

If port `8080` is taken:

```bash
SKINFONY_PORT=8090 docker compose up --build
```

Windows CMD:

```cmd
set SKINFONY_PORT=8090 && docker compose up --build
```

PowerShell:

```powershell
$env:SKINFONY_PORT="8090"; docker compose up --build
```

Stop:

```bash
docker compose down
```

Redis is included in Docker Compose and is optional. The API keeps working with memory caching only.

### Without Docker

```bash
cargo run --release
```

Rust 1.88 or newer is required. On Windows, install Visual Studio Build Tools with the C++ workload, or use Docker.

Configuration is read from environment variables. See `.env.example` for the available settings.

MIT licensed. Not affiliated with Mojang or Microsoft.
