use crate::db::{KeyRow, RecentRow};
use chrono::Local;

const STYLE: &str = r#"
:root{--bg:#0f1115;--card:#171a21;--line:#262b36;--fg:#e6e9ef;--mut:#8b93a7;--acc:#4f8cff;--ok:#2ecc71;--bad:#ff5d5d}
*{box-sizing:border-box}body{margin:0;background:var(--bg);color:var(--fg);font:14px/1.55 -apple-system,"Segoe UI",Roboto,"Noto Sans SC",sans-serif}
header{display:flex;align-items:center;gap:14px;padding:18px 26px;border-bottom:1px solid var(--line);flex-wrap:wrap}
h1{font-size:16px;margin:0;font-weight:600}header .sp{flex:1}
button{background:var(--acc);color:#fff;border:0;border-radius:7px;padding:7px 13px;font-size:13px;cursor:pointer}
button.ghost{background:transparent;border:1px solid var(--line);color:var(--mut)}
button.sm{padding:3px 9px;font-size:12px}
main{padding:22px 26px;max-width:1180px}
.card{background:var(--card);border:1px solid var(--line);border-radius:12px;padding:16px 18px;margin-bottom:18px}
.card h2{font-size:13px;margin:0 0 12px;color:var(--mut);font-weight:600;letter-spacing:.04em;text-transform:uppercase}
table{width:100%;border-collapse:collapse;font-size:13px}
th,td{text-align:left;padding:8px 10px;border-bottom:1px solid var(--line);white-space:nowrap}
th{color:var(--mut);font-weight:500}tr:last-child td{border-bottom:0}
code,.mono{font-family:ui-monospace,SFMono-Regular,Menlo,monospace}
.token{background:#0b0d11;border:1px dashed var(--acc);border-radius:8px;padding:10px;margin-top:10px;word-break:break-all;color:#bcd2ff}
.pill{border-radius:999px;padding:1px 8px;font-size:11px;border:1px solid var(--line);color:var(--mut)}
.pill.on{color:var(--ok);border-color:#245c3a}.pill.off{color:var(--bad);border-color:#5c2424}
.mut{color:var(--mut)}.right{text-align:right}
input{background:#0b0d11;border:1px solid var(--line);border-radius:7px;color:var(--fg);padding:7px 10px;font-size:13px}
.login{max-width:330px;margin:14vh auto;text-align:center}
.login input{width:100%;margin:10px 0}
a{color:var(--acc);text-decoration:none}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(220px,1fr));gap:12px}
.kpi{background:#12151b;border:1px solid var(--line);border-radius:10px;padding:12px 14px}
.kpi .v{font-size:20px;margin-top:4px}
"#;

fn head(title: &str) -> String {
    let mut s = String::new();
    s.push_str("<!doctype html><html lang=\"zh\"><head><meta charset=\"utf-8\">");
    s.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    s.push_str("<title>");
    s.push_str(title);
    s.push_str("</title><style>");
    s.push_str(STYLE);
    s.push_str("</style></head><body>");
    s
}

pub fn login_page(name: &str, bad_password: bool) -> String {
    let err = if bad_password { "密码错误" } else { "" };
    let mut s = head(&format!("{name} 控制台"));
    s.push_str("<form class=\"login card\" method=\"post\" action=\"/admin/login\">");
    s.push_str("<h1>");
    s.push_str(name);
    s.push_str(" 控制台</h1><p class=\"mut\">输入管理密码</p>");
    s.push_str("<input type=\"password\" name=\"password\" autofocus placeholder=\"管理密码\">");
    s.push_str("<button style=\"width:100%\">登录</button>");
    s.push_str("<p class=\"mut\" style=\"font-size:12px;margin-top:12px\">");
    s.push_str(err);
    s.push_str("</p></form></body></html>");
    s
}

fn fmt_ts(ts: Option<f64>) -> String {
    match ts {
        Some(v) if v > 0.0 => chrono::DateTime::from_timestamp(v as i64, 0)
            .map(|d| d.with_timezone(&Local).format("%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "-".into()),
        _ => "-".into(),
    }
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn num(v: i64) -> String {
    let s = v.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(c);
    }
    out
}

pub fn panel_page(
    name: &str,
    upstream: &str,
    keys: &[KeyRow],
    recent: &[RecentRow],
    nreq: i64,
    credits: &[(String, String)],
) -> String {
    let mut b = head(&format!("{name} 控制台"));
    b.push_str("<header><h1>");
    b.push_str(name);
    b.push_str(" 控制台</h1><span class=\"mut\" style=\"font-size:12px\">upstream ");
    b.push_str(&esc(upstream));
    b.push_str("</span>");
    b.push_str(&format!("<span class=\"pill\">{} keys</span>", keys.len()));
    b.push_str(&format!("<span class=\"pill\">{nreq} 次请求</span>"));
    b.push_str("<span class=\"sp\"></span>");
    b.push_str("<form method=\"post\" action=\"/admin/logout\" style=\"margin:0\">");
    b.push_str("<button class=\"ghost sm\">退出</button></form></header><main>");

    if !credits.is_empty() {
        b.push_str("<div class=\"card\"><h2>上游额度</h2><div class=\"grid\">");
        for (label, value) in credits {
            b.push_str(&format!(
                "<div class=\"kpi\"><div class=\"mut\">{}</div><div class=\"v\">{}</div></div>",
                esc(label),
                esc(value)
            ));
        }
        b.push_str("</div></div>");
    }

    b.push_str("<div class=\"card\"><h2>API Keys</h2>");
    b.push_str("<p class=\"mut\">新建时只显示一次明文；服务端只存 SHA-256。</p>");
    b.push_str("<div style=\"display:flex;gap:8px;margin:12px 0\">");
    b.push_str("<input id=\"name\" placeholder=\"名称，例如 hermes / laptop / phone\" style=\"flex:1;max-width:320px\">");
    b.push_str("<button onclick=\"createKey()\">创建 Key</button></div><div id=\"newkey\"></div>");
    b.push_str(
        "<table><thead><tr><th>名称</th><th>Key</th><th>状态</th><th class=\"right\">24h 请求</th>\
<th class=\"right\">24h tokens</th><th class=\"right\">7d tokens</th><th class=\"right\">累计 tokens</th>\
<th>最后使用</th><th></th></tr></thead><tbody>",
    );
    if keys.is_empty() {
        b.push_str("<tr><td colspan=\"9\" class=\"mut\">还没有 key</td></tr>");
    }
    for k in keys {
        let state = if k.disabled {
            "<span class=\"pill off\">已停用</span>"
        } else {
            "<span class=\"pill on\">启用</span>"
        };
        b.push_str(&format!(
            "<tr><td>{}</td><td class=\"mono mut\">{}…</td><td>{}</td>\
<td class=\"right\">{}</td><td class=\"right\">{}</td><td class=\"right\">{}</td>\
<td class=\"right\">{}</td><td class=\"mut\">{}</td><td class=\"right\">\
<button class=\"ghost sm\" onclick=\"toggle({})\">{}</button> \
<button class=\"ghost sm\" onclick=\"del({})\">删除</button></td></tr>",
            esc(&k.name),
            esc(&k.prefix),
            state,
            num(k.requests_24h),
            num(k.tokens_24h),
            num(k.tokens_7d),
            num(k.tokens_total),
            fmt_ts(k.last_used),
            k.id,
            if k.disabled { "启用" } else { "停用" },
            k.id
        ));
    }
    b.push_str("</tbody></table></div><div class=\"card\"><h2>最近请求</h2><table><thead><tr>");
    b.push_str("<th>时间</th><th>Key</th><th>模型</th><th>状态</th><th>流式</th>");
    b.push_str("<th class=\"right\">prompt</th><th class=\"right\">completion</th><th class=\"right\">耗时</th>");
    b.push_str("</tr></thead><tbody>");
    if recent.is_empty() {
        b.push_str("<tr><td colspan=\"8\" class=\"mut\">还没有请求</td></tr>");
    }
    for r in recent {
        b.push_str(&format!(
            "<tr><td class=\"mut\">{}</td><td>{}</td><td class=\"mono\">{}</td>\
<td>{}</td><td>{}</td><td class=\"right\">{}</td><td class=\"right\">{}</td>\
<td class=\"right mut\">{} ms</td></tr>",
            fmt_ts(Some(r.ts)),
            esc(&r.name),
            esc(&r.model),
            r.status.map(|s| s.to_string()).unwrap_or_else(|| "-".into()),
            if r.streamed { "是" } else { "否" },
            r.prompt.map(num).unwrap_or_else(|| "-".into()),
            r.completion.map(num).unwrap_or_else(|| "-".into()),
            r.latency_ms.unwrap_or(0)
        ));
    }
    b.push_str("</tbody></table></div></main><script>");
    b.push_str("function esc(s){return (s||'').replace(/[&<>\"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','\"':'&quot;',\"'\":'&#39;'}[c]))}");
    b.push_str("async function createKey(){const name=document.getElementById('name').value.trim();");
    b.push_str("const r=await fetch('/admin/api/keys',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({name})});");
    b.push_str("if(!r.ok){alert('请先登录');return}const d=await r.json();");
    b.push_str("document.getElementById('newkey').innerHTML='<div class=\"token\">'+esc(d.token)+'</div>';setTimeout(()=>location.reload(),400)}");
    b.push_str("async function toggle(id){await fetch('/admin/api/keys/'+id+'/toggle',{method:'POST'});location.reload()}");
    b.push_str("async function del(id){if(!confirm('删除这个 key 及其用量记录？'))return;await fetch('/admin/api/keys/'+id,{method:'DELETE'});location.reload()}");
    b.push_str("</script></body></html>");
    b
}
