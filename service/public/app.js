// OpenJavis UI — 로그인, 기기 등록, 원격 제어
const $ = (s) => document.querySelector(s);
const api = async (path, opts = {}) => {
  const res = await fetch(path, { headers: { "content-type": "application/json" }, ...opts });
  let data = null; try { data = await res.json(); } catch {}
  if (!res.ok) throw new Error(data?.error || `HTTP ${res.status}`);
  return data;
};
const msg = (el, text, kind = "") => { el.textContent = text; el.className = `msg ${kind}`; };

let selectedDevice = null;

async function refresh() {
  try {
    const me = await api("/api/me");
    $("#who").textContent = me.user.email;
    $("#logout").hidden = false;
    $("#auth").hidden = true;
    $("#dash").hidden = false;
    await loadDevices();
  } catch {
    $("#auth").hidden = false;
    $("#dash").hidden = true;
    $("#who").textContent = "";
    $("#logout").hidden = true;
  }
}

async function loadDevices() {
  const { devices } = await api("/api/devices");
  const ul = $("#devices");
  ul.innerHTML = "";
  if (!devices.length) {
    ul.innerHTML = `<li class="muted">등록된 기기가 없습니다. "새 기기 등록 코드"를 눌러 Mac 에서 페어링하세요.</li>`;
    return;
  }
  for (const d of devices) {
    const li = document.createElement("li");
    if (d.id === selectedDevice) li.classList.add("sel");
    li.innerHTML = `<span class="dot ${d.online ? "on" : ""}"></span>
      <span class="grow"><strong>${escapeHtml(d.name)}</strong>
        <span class="muted"> · ${d.online ? "온라인" : "오프라인"}</span></span>`;
    li.addEventListener("click", () => selectDevice(d));
    ul.appendChild(li);
  }
}

function selectDevice(d) {
  selectedDevice = d.id;
  $("#ctlDevice").textContent = `· ${d.name} (${d.online ? "온라인" : "오프라인"})`;
  loadDevices();
}

async function cu(method, params = {}) {
  if (!selectedDevice) throw new Error("먼저 기기를 선택하세요");
  const out = $("#out");
  out.textContent = `→ ${method} …`;
  const r = await api(`/api/devices/${selectedDevice}/cu`, { method: "POST", body: JSON.stringify({ method, params }) });
  out.textContent = JSON.stringify(r.result ?? r, null, 2);
  return r;
}

const escapeHtml = (s) => String(s).replace(/[&<>"]/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" }[c]));

// ── 로그인 ─────────────────────────────────────────
$("#authForm").addEventListener("submit", async (e) => {
  e.preventDefault();
  await doAuth("/api/login", "로그인");
});
$("#signupBtn").addEventListener("click", () => doAuth("/api/signup", "회원가입"));

async function doAuth(path, label) {
  try {
    await api(path, { method: "POST", body: JSON.stringify({ email: $("#email").value, password: $("#password").value }) });
    msg($("#authMsg"), `${label} 성공`, "ok");
    await refresh();
  } catch (err) {
    msg($("#authMsg"), err.message, "err");
  }
}

$("#logout").addEventListener("click", async () => {
  await api("/api/logout", { method: "POST" });
  selectedDevice = null;
  await refresh();
});

// ── 기기 등록 ──────────────────────────────────────
$("#pairBtn").addEventListener("click", async () => {
  try {
    const { code } = await api("/api/pair-code", { method: "POST" });
    msg($("#pairMsg"), `코드: ${code} (10분간 유효)`, "ok");
    $("#pairMsg").innerHTML = `코드: <span class="codepill">${code}</span> · 10분 유효<br>
      <span class="muted">Mac 에서 실행:</span><br>
      <code class="codepill">node service/agent.mjs --pair ${code} --name "내 Mac"</code>`;
  } catch (err) { msg($("#pairMsg"), err.message, "err"); }
});

// ── 제어 ──────────────────────────────────────────
document.querySelectorAll("[data-cu]").forEach((b) =>
  b.addEventListener("click", () => cu(b.dataset.cu).catch((e) => msg($("#pairMsg"), e.message, "err"))));
$("#pressBtn").addEventListener("click", () => cu("pressKey", { key: $("#keyCombo").value }).catch((e) => alert(e.message)));
$("#typeBtn").addEventListener("click", () => cu("typeText", { text: $("#typeText").value }).catch((e) => alert(e.message)));

refresh();
