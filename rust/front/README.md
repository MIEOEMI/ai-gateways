# ai-gateway-front

Rust 前置网关：给 WorkBuddy / Trae 反代上游加一层独立的 **API key 鉴权、按 key 记账、单个网页面板**。

一个二进制，两个实例：

| 实例 | 监听 | 上游 | 面板 |
|---|---|---|---|
| `ai-gateway-front-wb` | `10.1.1.5:8787` | `127.0.0.1:8787`（converter.py） | `http://10.1.1.5:8787/` |
| `ai-gateway-front-trae` | `10.1.1.5:8791` | `127.0.0.1:8791`（trae_proxy.py） | `http://10.1.1.5:8791/` |

公网入口（Caddy + frp）：`https://funnycode.site/ai/wb/v1/...`、`https://funnycode.site/ai/trae/v1/...`

## 它做什么

- `Authorization: Bearer <key>` 校验（key 只存 SHA-256，明文只显示一次）
- 每个实例自带 key 存储与面板：创建 / 停用 / 删除 key，看每个 key 的 24h、7d、累计请求数与 tokens
- 记录每次请求：模型、状态码、是否流式、prompt/completion tokens、耗时、来源 IP
- `/v1/*` 原样转发到上游（含 SSE 流式转发与尾包 usage 解析），请求头只替换 Authorization
- 面板用密码登录（HMAC 签名 cookie，12h），`/health` 给探针用

## 为什么上游还是 Python

`converter.py`（WorkBuddy）与 `trae_proxy.py`（Trae）是与上游私有协议打交道的适配层：账号池、cookie 刷新、签到、脱敏、AES 信封、设备指纹、anthropic/responses 协议转换，合计约 3.7 万行逆向代码。这一层保持原样，Rust 只接管 HTTP 面（鉴权、路由、记账、流式转发、面板）。后续可以按模块逐步搬，但不必一次性推倒。

## 运行

```bash
cargo build --release

GATEWAY_NAME=WorkBuddy \
GATEWAY_HOST=10.1.1.5 GATEWAY_PORT=8787 \
GATEWAY_DB=/srv/ai-gateways/front-wb/keys.db \
GATEWAY_ADMIN_PASSWORD=... GATEWAY_SESSION_SECRET=... \
UPSTREAM_BASE=http://127.0.0.1:8787 \
UPSTREAM_KEY=... \
UPSTREAM_CREDITS_PATH=/api/usage_summary \
./target/release/ai-gateway-portal
```

环境变量：

| 变量 | 说明 |
|---|---|
| `GATEWAY_NAME` | 面板显示名 |
| `GATEWAY_HOST` / `GATEWAY_PORT` | 监听地址 |
| `GATEWAY_DB` | SQLite 路径（每个实例独立） |
| `GATEWAY_ADMIN_PASSWORD` | 面板登录密码 |
| `GATEWAY_SESSION_SECRET` | 面板 cookie 签名密钥 |
| `UPSTREAM_BASE` | 上游网关地址 |
| `UPSTREAM_KEY` | 上游网关要求的 key |
| `UPSTREAM_CREDITS_PATH` | 面板顶部的额度查询路径（可空） |

## 实测

- 空闲 RSS 1–2 MB（同功能 Python 版 43 MB）
- 单条非流式补全、SSE 流式、按 key 记账均通过
- 跨实例 key 不通用（8787 的 key 调 8791 返回 401）
