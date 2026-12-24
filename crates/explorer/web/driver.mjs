// One private browser per invocation. Only this fixed set of operations crosses
// stdin. Playwright refs and raw accessibility snapshots live for one read.
import { chromium } from "playwright";
import { createInterface } from "node:readline";

let browser, page, origin, active, allow, observed;
let controls = [];
function checkOrigin() {
  if (!active || new URL(page.url()).origin !== origin) throw Error("Out of scope");
}

async function open({ url, headed, signIn, screenshots, allow: actions, observe: labels }) {
  origin = new URL(url).origin;
  allow = actions;
  observed = labels;
  active = !signIn;
  const channel = process.env.SPEC_EXPLORER_BROWSER_CHANNEL || undefined;
  if (channel && !["chrome", "msedge"].includes(channel)) throw Error("Unknown browser channel");
  browser = await chromium.launch({ headless: !headed, channel });
  const context = await browser.newContext({
    acceptDownloads: false, serviceWorkers: "block",
    ...(screenshots && { viewport: { width: 1440, height: 1080 } }),
  });
  page = await context.newPage();
  page.setDefaultTimeout(8000);
  // During manual sign-in the human controls redirects and popups. After
  // handoff the driver only operates in the original tab on the given origin.
  context.on("page", tab => {
    if (active && tab !== page) void tab.close().catch(() => {});
  });
  await context.route("**/*", route => {
    const r = route.request();
    if (active && r.isNavigationRequest() && new URL(r.url()).origin !== origin)
      return route.abort();
    return route.continue();
  });
  const response = await page.goto(url, { waitUntil: "domcontentloaded", timeout: 45000 });
  if (active) checkOrigin();
  if (active && response && !response.ok()) return response.status();
}

const roles = new Set(["button", "link", "tab", "menuitem", "checkbox", "radio", "switch",
  "textbox", "searchbox", "option", "heading", "dialog", "alert", "status", "region"]);
const states = ["selected", "disabled", "checked", "expanded", "pressed"];

function includes(scope, role, label) {
  const names = scope[role];
  return Array.isArray(names) && (names.includes("*") || names.includes(label));
}

function plainField(el) {
  return el.matches("input:not([type]),input[type=text],input[type=search],textarea") &&
    !/password|one-time-code|cc-/i.test(el.autocomplete);
}

async function observe() {
  checkOrigin();
  const tree = await page.ariaSnapshotJSON({ mode: "ai" });
  const rows = [];
  async function visit(nodes) {
    for (const node of nodes) {
      if (!node || typeof node !== "object" || node.role === "iframe") continue;
      const { role, ref } = node;
      // Never read field text, placeholders, link URLs or arbitrary body text.
      const label = node.name || (["alert", "status"].includes(role) && node.text);
      if (roles.has(role) && typeof label === "string" && label.trim() &&
          Buffer.byteLength(label) <= 240 && !label.includes("://") && !/[@\p{Cc}]/u.test(label) &&
          (includes(allow, role, label) || includes(observed, role, label)) && /^e\d+$/.test(ref)) {
        const locator = page.locator("aria-ref=" + ref);
        const field = role === "textbox" || role === "searchbox";
        if (!field || await locator.evaluate(plainField)) {
          rows.push({ locator, node: { role, label, states: states.filter(k => node[k] === true) } });
          if (rows.length > 128) throw Error("Too many controls");
        }
      }
      if (Array.isArray(node.children)) await visit(node.children);
    }
  }
  await visit(tree);
  checkOrigin();
  controls = rows;
  return rows.map(row => row.node);
}

async function perform({ node, input, op }) {
  checkOrigin();
  const found = controls.filter(c => c.node.label === node.label && c.node.role === node.role);
  controls = [];
  const field = node.role === "textbox" || node.role === "searchbox";
  if (!includes(allow, node.role, node.label) || found.length !== 1 ||
      found[0].node.states.includes("disabled") ||
      (op === "perform" && field !== (typeof input === "string")))
    throw Error("Invalid control");
  const target = found[0].locator.and(page.getByRole(node.role, { name: node.label, exact: true }));
  if (!await target.isVisible() || !await target.isEnabled() ||
      (field && !await target.evaluate(plainField))) throw Error("Stale control");
  checkOrigin();
  if (op === "reveal") await target.scrollIntoViewIfNeeded();
  else if (field) await target.fill(input);
  else await target.click();
  checkOrigin();
}

async function screenshot() {
  checkOrigin();
  const { width, height } = page.viewportSize();
  const points = await Promise.all(controls.map(async ({ locator, node }) => {
    if (!includes(allow, node.role, node.label)) return null;
    const box = await locator.boundingBox({ timeout: 1000 }).catch(() => null);
    if (!box) return null;
    const x = (box.x + box.width / 2) / width;
    const y = (box.y + box.height / 2) / height;
    if (!(x >= 0 && x <= 1 && y >= 0 && y <= 1)) return null;
    return [Math.round(x * 10000), Math.round(y * 10000)];
  }));
  // Capture only the current tab's viewport, after the sign-in handoff.
  // Field masks cannot hide arbitrary page content, including reflected input.
  const png = await page.screenshot({
    type: "png", scale: "css", caret: "hide",
    mask: [page.locator(
      'input:visible:not([type=button],[type=submit],[type=radio],[type=checkbox],:placeholder-shown), textarea:visible, [contenteditable]:visible:not([contenteditable=false]), iframe:visible'
    )],
    maskColor: "#e2e5e9",
  });
  checkOrigin();
  return { png: png.toString("base64"), points };
}

try {
  for await (const line of createInterface({ input: process.stdin })) {
    try {
      const msg = JSON.parse(line);
      let nodes, picture, status;
      switch (msg.op) {
        case "open": status = await open(msg); break;
        case "ready": active = true; checkOrigin(); break;
        case "observe": nodes = await observe(); break;
        case "screenshot": picture = await screenshot(); break;
        case "reveal":
        case "perform": await perform(msg); break;
        default: throw Error("Invalid operation");
      }
      console.log(JSON.stringify({ ok: true, nodes, picture, status }));
    } catch {
      // Playwright exceptions may contain the page, selectors or field values.
      console.log(JSON.stringify({ ok: false }));
      break;
    }
  }
} finally {
  await browser?.close();
}
