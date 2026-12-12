//! Page the player's browser shows when it comes back from signing in with
//! Microsoft. It is served once, by the launcher itself, and loads nothing from
//! the network: styles, logo and text are all inline.

use auth_system::CLEAN_URL_SCRIPT;
use base64::engine::general_purpose::STANDARD;
use base64::Engine;

const FOX: &[u8] = include_bytes!("../../src/assets/takumi-fox.png");

/// Same palette as the launcher (`app.css`), following the system theme.
const STYLE: &str = "
:root{--bg:#0d0d11;--surface:#16161c;--border:#2b2b36;--text:#ededf2;--muted:#9797a6;--soft:rgba(220,20,60,.14);
--ok:#3ecf8e;--bad:#ff5c6c;color-scheme:dark}
@media(prefers-color-scheme:light){:root{--bg:#f5f5f8;--surface:#fff;--border:#d5d5e0;--text:#23232f;--muted:#646477;
--soft:rgba(220,20,60,.075);--ok:#12784d;--bad:#c3243b;color-scheme:light}}
*{box-sizing:border-box;margin:0}
body{min-height:100vh;display:flex;flex-direction:column;align-items:center;justify-content:center;gap:24px;padding:24px;
background:radial-gradient(circle at 50% 0,var(--soft),transparent 60%),var(--bg);color:var(--text);
font:15px/1.55 'Segoe UI',system-ui,-apple-system,sans-serif}
main{width:100%;max-width:430px;padding:36px 34px;text-align:center;background:var(--surface);
border:1px solid var(--border);border-top:2px solid #dc143c;border-radius:12px;box-shadow:0 24px 70px rgba(0,0,0,.22)}
.brand{display:flex;align-items:center;justify-content:center;gap:10px;margin-bottom:28px;font-weight:750;
letter-spacing:.14em}
.fox{width:34px;height:34px;background:linear-gradient(170deg,#f02a52,#dc143c 55%,#8f0d27);
-webkit-mask:var(--fox) center/contain no-repeat;mask:var(--fox) center/contain no-repeat}
.mark{width:56px;height:56px;margin:0 auto 18px;display:block;fill:none;stroke:currentColor;stroke-width:2;
stroke-linecap:round;stroke-linejoin:round}
.ok{color:var(--ok)}.bad{color:var(--bad)}
h1{font-size:23px;font-weight:650;letter-spacing:-.02em;margin-bottom:10px;overflow-wrap:anywhere}
p{overflow-wrap:anywhere}
.next{margin-top:18px;padding-top:18px;border-top:1px solid var(--border);color:var(--muted)}
footer{max-width:430px;text-align:center;font-size:11px;color:var(--muted)}
";

/// `result` is the Minecraft name that signed in, or why it did not work.
pub fn render(result: Result<&str, &String>) -> String {
    let (class, mark, title, text, next) = match result {
        Ok(username) => (
            "ok",
            "M7.5 12.5l3 3 6-6.5",
            types::t!("¡Listo, {name}!", "All set, {name}!", name = username),
            types::t!(
                "Tu cuenta de Microsoft ya está conectada a Takumi Launcher.",
                "Your Microsoft account is now connected to Takumi Launcher."
            )
            .to_string(),
            types::t!(
                "Ya puedes cerrar esta pestaña y volver al launcher.",
                "You can close this tab and go back to the launcher."
            ),
        ),
        Err(error) => (
            "bad",
            "M12 7.5v5.5M12 16.4v.1",
            types::t!("No se ha iniciado sesión", "You're not signed in").to_string(),
            error.clone(),
            types::t!(
                "Cierra esta pestaña y vuelve al launcher para intentarlo de nuevo.",
                "Close this tab and go back to the launcher to try again."
            ),
        ),
    };
    let lang = types::i18n::code(types::i18n::lang());
    let fox = STANDARD.encode(FOX);
    let (title, text) = (escape(&title), escape(&text));
    let notice = types::t!(
        "NO ES UN PRODUCTO OFICIAL DE MINECRAFT. NO ESTÁ APROBADO POR MOJANG NI POR MICROSOFT NI ASOCIADO CON ELLOS.",
        "NOT AN OFFICIAL MINECRAFT PRODUCT. NOT APPROVED BY OR ASSOCIATED WITH MOJANG OR MICROSOFT."
    );
    format!(
        r#"<!DOCTYPE html>
<html lang="{lang}" style="--fox:url(data:image/png;base64,{fox})">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width,initial-scale=1">
<title>{title} · Takumi Launcher</title>
<link rel="icon" type="image/png" href="data:image/png;base64,{fox}">
<style>{STYLE}</style>
</head>
<body>
<main>
<div class="brand"><div class="fox"></div>TAKUMI</div>
<svg class="mark {class}" viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="10.5"/><path d="{mark}"/></svg>
<h1>{title}</h1>
<p>{text}</p>
<p class="next">{next}</p>
</main>
<footer>{notice}</footer>
<script>{CLEAN_URL_SCRIPT}</script>
</body>
</html>
"#
    )
}

/// Error messages may carry text written by a server.
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shows_the_outcome() {
        let page = render(Ok("Takumi_01"));
        assert!(page.contains("Takumi_01") && page.contains("mark ok"));
        let page = render(Err(&"sin Minecraft".to_string()));
        assert!(page.contains("sin Minecraft") && page.contains("mark bad"));
    }

    #[test]
    fn escapes_text_from_outside() {
        let page = render(Err(&"<img src=x onerror=\"a\">&".to_string()));
        assert!(!page.contains("<img"));
        assert!(page.contains("&lt;img src=x onerror=&quot;a&quot;&gt;&amp;"));
    }

    #[test]
    fn loads_nothing_from_the_network() {
        let page = render(Ok("Takumi_01"));
        assert!(!page.contains("http://") && !page.contains("https://"));
    }
}
