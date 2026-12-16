//! Counted tabs in a new, temporary target of an authorized local Chromium session.
use super::{
    Fields,
    inventory::Selection,
    private_url,
    source::{Source, listing_info, mobbin, uuid},
};
use anyhow::{Context, Result, anyhow, bail, ensure};
use regex::Regex;
use serde_json::{Value, json};
use std::{collections::BTreeSet, net::TcpStream, time::Duration};
use tungstenite::{Message, WebSocket, stream::MaybeTlsStream};

struct Browser {
    ws: WebSocket<MaybeTlsStream<TcpStream>>,
    sequence: u64,
    session: Option<String>,
}

impl Browser {
    fn connect(cdp: &str) -> Result<Self> {
        let mut url = private_url(cdp)?;
        if matches!(url.scheme(), "http" | "https") {
            let client = reqwest::blocking::Client::builder()
                .timeout(Duration::from_secs(8))
                .no_proxy()
                .redirect(reqwest::redirect::Policy::none())
                .build()?;
            let info: Value = client
                .get(format!("{}/json/version", cdp.trim_end_matches('/')))
                .send()?
                .error_for_status()?
                .json()?;
            url = private_url(info["webSocketDebuggerUrl"].text())?;
        }
        ensure!(
            matches!(url.scheme(), "ws" | "wss"),
            "Expected a local Chromium endpoint"
        );
        let stream = url
            .socket_addrs(|| None)?
            .into_iter()
            .find_map(|addr| TcpStream::connect_timeout(&addr, Duration::from_secs(8)).ok())
            .context("Cannot connect to Chromium")?;
        stream.set_read_timeout(Some(Duration::from_secs(30)))?;
        stream.set_write_timeout(Some(Duration::from_secs(8)))?;
        let (ws, _) = tungstenite::client_tls(url.as_str(), stream)
            .map_err(|_| anyhow!("Failed to open local debugger socket"))?;
        Ok(Self {
            ws,
            sequence: 0,
            session: None,
        })
    }

    fn send(&mut self, method: &str, params: Value) -> Result<u64> {
        self.sequence += 1;
        let mut msg = json!({"id":self.sequence,"method":method,"params":params});
        if let Some(s) = &self.session {
            msg["sessionId"] = json!(s);
        }
        self.ws.send(Message::Text(msg.to_string().into()))?;
        Ok(self.sequence)
    }
    fn call(&mut self, method: &str, params: Value) -> Result<Value> {
        let id = self.send(method, params)?;
        loop {
            let msg = self.ws.read()?;
            if !msg.is_text() {
                continue;
            }
            let event: Value = serde_json::from_str(msg.to_text()?)?;
            if event["method"] == "Fetch.requestPaused" {
                self.send("Fetch.failRequest",json!({"requestId":event["params"]["requestId"],"errorReason":"BlockedByClient"}))?;
            }
            if event["id"] == id {
                ensure!(!event.has("error"), "Chromium could not execute {method}");
                return Ok(event["result"].clone());
            }
        }
    }
    fn page<T>(&mut self, f: impl FnOnce(&mut Self) -> Result<T>) -> Result<T> {
        let id =
            self.call("Target.createTarget", json!({"url":"about:blank"}))?["targetId"].clone();
        let result = (|| {
            let reply = self.call(
                "Target.attachToTarget",
                json!({"targetId":id,"flatten":true}),
            )?;
            self.session = Some(
                reply["sessionId"]
                    .as_str()
                    .context("No page session")?
                    .into(),
            );
            self.call("Network.enable", json!({}))?;
            self.call("Network.setCacheDisabled", json!({"cacheDisabled":true}))?;
            self.call("Network.setBypassServiceWorker", json!({"bypass":true}))?;
            self.call("Fetch.enable",json!({"patterns":[{"resourceType":"Image"},{"resourceType":"Media"},{"resourceType":"Font"}]}))?;
            f(self)
        })();
        self.session = None;
        self.call("Target.closeTarget", json!({"targetId":id}))?;
        result
    }
    fn eval(&mut self, js: &str) -> Result<Value> {
        let result = self.call(
            "Runtime.evaluate",
            json!({"expression":js,"returnByValue":true,"awaitPromise":true}),
        )?;
        ensure!(
            !result.has("exceptionDetails"),
            "Cannot inspect visible listing"
        );
        Ok(result["result"]["value"].clone())
    }

    fn collect(&mut self, kind: &str, app: &str) -> Result<Vec<String>> {
        let mut chosen = None;
        for _ in 0..40 {
            let labels=self.eval(r#"[...document.querySelectorAll('[role=tab],a[href],button')].map(el=>el.getClientRects().length ? [el.innerText||'',el.getAttribute('aria-label')||''] : [])"#)?;
            for (i, pair) in labels.items().iter().enumerate() {
                if let Some(n) = pair.items().iter().find_map(|v| tab_count(v.text(), kind)) {
                    chosen = Some((i, n));
                    break;
                }
            }
            if chosen.is_some() {
                break;
            }
            wait();
        }
        let (index, total) =
            chosen.with_context(|| format!("The visible {kind} tab did not expose its total"))?;
        self.eval(&format!(
            "document.querySelectorAll('[role=tab],a[href],button')[{index}].click()"
        ))?;
        let mut found = BTreeSet::new();
        let mut quiet = 0;
        for _ in 0..2000 {
            wait();
            let before = found.len();
            let page = self.eval(include_str!("listing.js"))?;
            ensure!(
                page.is_array(),
                "Cannot identify one visible {kind} listing"
            );
            for href in page.items() {
                if let Some(id) = linked_id(href.text(), kind, app) {
                    found.insert(id);
                }
            }
            if found.len() == total {
                return Ok(found.into_iter().collect());
            }
            if found.len() > total {
                break;
            }
            let moved = self.eval(include_str!("advance.js"))? == true;
            quiet = if !moved && before == found.len() {
                quiet + 1
            } else {
                0
            };
            if quiet >= 15 {
                break;
            }
        }
        bail!(
            "Mobbin {kind} tab yielded {} distinct IDs against its displayed total of {total}",
            found.len()
        )
    }
}

fn wait() {
    std::thread::sleep(Duration::from_millis(300));
}

fn tab_count(label: &str, kind: &str) -> Option<usize> {
    use std::sync::LazyLock;
    static RE: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)^(?:(flows|screens)\s*[\[(]?\s*(\d+)\s*[\])]?|(\d+)\s+(flows|screens))$")
            .unwrap()
    });
    let normalized = label.trim().replace(',', "");
    let c = RE.captures(&normalized)?;
    if !c.get(1).or(c.get(4))?.as_str().eq_ignore_ascii_case(kind) {
        return None;
    }
    c.get(2).or(c.get(3))?.as_str().parse().ok()
}
fn linked_id(link: &str, kind: &str, app: &str) -> Option<String> {
    let url = mobbin(link).ok()?;
    let path = url.path().trim_end_matches('/');
    let listing = path.starts_with("/apps/");
    if listing && !path.split('/').nth(2)?.ends_with(app) {
        return None;
    }
    if let Some((_, id)) = path.rsplit_once(&format!("/{kind}/")) {
        return uuid(id).ok().map(str::to_string);
    }
    if listing {
        let keys = if kind == "flows" {
            ["flow", "flowId", "selectedFlowId"]
        } else {
            ["screen", "screenId", "selectedScreenId"]
        };
        for key in keys {
            let mut values = url.query_pairs().filter(|(k, _)| k == key);
            if let Some((_, id)) = values.next()
                && values.next().is_none()
                && uuid(&id).is_ok()
            {
                return Some(id.into_owned());
            }
        }
    }
    None
}

pub fn enumerate(
    listing: &str,
    release: Option<&str>,
    cdp: &str,
    source: &impl Source,
) -> Result<Selection> {
    let (_, app) = listing_info(listing)?;
    let mut browser = Browser::connect(cdp)?;
    let existing = browser.call("Target.getTargets", json!({}))?;
    let start = existing["targetInfos"]
        .items()
        .iter()
        .map(|v| v["url"].text())
        .find(|u| {
            u.starts_with(&format!("{}/", listing.trim_end_matches('/')))
                && release.is_some_and(|r| u.contains(r))
        })
        .unwrap_or(listing);
    let (flows,screens)=browser.page(|page|{
        page.call("Page.navigate",json!({"url":start}))?;
        for _ in 0..40{
            wait();
            if page.eval("location.pathname")?.text().contains(app)&&page.eval("document.readyState")?!="loading"{break;}
        }
        let actual=mobbin(page.eval("location.href")?.text())?;
        ensure!(actual.path().contains(app),"Browser could not open this app listing");
        if let Some(id)=release && !actual.as_str().contains(id){
            uuid(id)?;
            page.eval(&format!(r#"[...document.querySelectorAll('a[href*="{id}"]')].find(e=>e.getClientRects().length)?.click()"#))?;
            wait();
        }
        let flows=page.collect("flows",app)?;
        let screens=page.collect("screens",app)?;
        Ok((flows,screens))
    })?;
    let release = if let Some(r) = release {
        json!(r)
    } else {
        source.detail("screens", screens.first().context("No visible screens")?)?["appVersionId"]
            .clone()
    };
    let mut selected = Selection::inventory(
        json!({"listing":listing,"release":release,"flows":flows,"screens":screens,"totals":{"flows":flows.len(),"screens":screens.len()}}),
    )?;
    selected.origin = "Mobbin release tabs";
    Ok(selected)
}

#[cfg(test)]
mod tests {
    use super::*;
    const APP: &str = "00000000-0000-0000-0000-000000000000";
    const ID: &str = "00000000-0000-0000-0000-000000000001";

    #[test]
    fn tab_totals_and_app_scoped_links() {
        for label in ["Screens (1,204)", "Screens\n1,204", "1204 screens"] {
            assert_eq!(tab_count(label, "screens"), Some(1204));
        }
        assert_eq!(tab_count("Recommended screens (52)", "screens"), None);
        assert_eq!(
            linked_id(
                &format!("https://mobbin.com/apps/app-web-{APP}?flowId={ID}"),
                "flows",
                APP
            )
            .as_deref(),
            Some(ID)
        );
        assert_eq!(
            linked_id(
                &format!("https://mobbin.com/apps/app-web-{ID}/screens/{ID}"),
                "screens",
                APP
            ),
            None
        );
        assert_eq!(
            linked_id(&format!("https://example.org/screens/{ID}"), "screens", APP),
            None
        );
    }

    #[test]
    #[ignore = "requires SPEC_TEST_CDP pointing at a local Chromium debugger"]
    fn paginated_tabs() -> Result<()> {
        let mut browser = Browser::connect(&std::env::var("SPEC_TEST_CDP")?)?;
        browser.page(|p|{
            let html=r#"<base href="https://mobbin.com/">
                <button onclick="flows()">Flows (2)</button>
                <button onclick="screens()">Screens 3</button>
                <main><section role="tabpanel" id="items"></section></main>
                <script>
                function link(kind,n) {return '<a href="/'+kind+'/00000000-0000-0000-0000-00000000000'+n+'">item</a>';}
                function flows(){items.innerHTML=link('flows',1)+'<button onclick="more()">Load more</button>';}
                function more(){items.innerHTML=link('flows',1)+link('flows',2);}
                function screens(){items.innerHTML=[3,4,5].map(n=>link('screens',n)).join('');}
                flows();</script>"#;
            p.eval(&format!("document.open();document.write({});document.close();",json!(html)))?;
            assert_eq!(p.collect("flows",APP)?.len(),2);
            assert_eq!(p.collect("screens",APP)?.len(),3);
            Ok(())
        })
    }
}
