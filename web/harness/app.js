// Minimal contract harness: probes the mocked REST endpoints and talks to the
// gateway WebSocket. No framework and no build step on purpose.

const REST_ENDPOINTS = [
  "/healthz",
  "/readyz",
  "/version",
  "/v1/users/@me",
  "/v1/ice",
  "/openapi.json",
];

const statusEl = document.getElementById("ws-status");
const statusLabel = document.getElementById("ws-status-label");
const logEl = document.getElementById("ws-log");
const pingButton = document.getElementById("send-ping");
const chatButton = document.getElementById("send-chat");
const reconnectButton = document.getElementById("reconnect");

let socket = null;

function setGatewayState(state, label) {
  statusEl.dataset.state = state;
  statusLabel.textContent = label;
}

function appendLog(kind, label) {
  const item = document.createElement("li");
  const kindEl = document.createElement("span");
  kindEl.className = "kind";
  kindEl.dataset.kind = kind;
  kindEl.textContent = label;

  const bodyEl = document.createElement("span");
  bodyEl.className = "body";
  bodyEl.textContent = new Date().toLocaleTimeString("pt-BR");

  item.append(kindEl, bodyEl);
  logEl.prepend(item);

  return bodyEl;
}

function logJson(kind, label, value) {
  const bodyEl = appendLog(kind, label);
  bodyEl.textContent = JSON.stringify(value, null, 2);
}

async function probe(card, endpoint) {
  const stateEl = card.querySelector(".state");
  const preEl = card.querySelector("pre");
  const started = performance.now();

  try {
    const response = await fetch(endpoint, { headers: { accept: "application/json" } });
    const elapsed = Math.round(performance.now() - started);
    const payload = await response.json();

    card.dataset.status = response.ok ? "ok" : "error";
    stateEl.textContent = `${response.status} ${response.statusText} · ${elapsed} ms`;

    if (endpoint === "/openapi.json") {
      const paths = Object.keys(payload.paths ?? {});
      preEl.textContent = `${payload.info?.title ?? "OpenAPI"} v${payload.info?.version ?? "?"}\npaths: ${paths.join(", ")}`;
    } else {
      preEl.textContent = JSON.stringify(payload, null, 2);
    }
  } catch (error) {
    card.dataset.status = "error";
    stateEl.textContent = "falha na requisição";
    preEl.textContent = String(error);
  }
}

function probeAll() {
  for (const card of document.querySelectorAll("[data-endpoint]")) {
    void probe(card, card.dataset.endpoint);
  }
}

function envelope(type, data) {
  return {
    v: 1,
    id: crypto.randomUUID(),
    type,
    ts: Date.now(),
    data,
  };
}

function send(type, data) {
  if (!socket || socket.readyState !== WebSocket.OPEN) {
    appendLog("error", "gateway").textContent = "sem conexão aberta";
    return;
  }
  const message = envelope(type, data);
  socket.send(JSON.stringify(message));
  logJson("out", type, message);
}

function connect() {
  if (socket) {
    socket.close();
    socket = null;
  }

  setGatewayState("connecting", "conectando…");
  const scheme = location.protocol === "https:" ? "wss" : "ws";
  socket = new WebSocket(`${scheme}://${location.host}/v1/gateway`);

  socket.addEventListener("open", () => {
    setGatewayState("online", "gateway conectado");
    appendLog("system", "open").textContent = "handshake concluído";
    pingButton.disabled = false;
    chatButton.disabled = false;
  });

  socket.addEventListener("message", (event) => {
    let payload;
    try {
      payload = JSON.parse(event.data);
    } catch {
      appendLog("system", "raw").textContent = String(event.data);
      return;
    }
    const kind = payload.type === "error" ? "error" : "in";
    logJson(kind, payload.type ?? "mensagem", payload);
  });

  socket.addEventListener("close", (event) => {
    setGatewayState("offline", `gateway offline (${event.code})`);
    appendLog("system", "close").textContent = `código ${event.code}${event.reason ? ` · ${event.reason}` : ""}`;
    pingButton.disabled = true;
    chatButton.disabled = true;
  });

  socket.addEventListener("error", () => {
    appendLog("error", "socket").textContent = "erro de transporte";
  });
}

pingButton.addEventListener("click", () => send("ping", {}));

chatButton.addEventListener("click", () =>
  send("chat.send", {
    conversation_id: crypto.randomUUID(),
    nonce: crypto.randomUUID(),
    content: "gg wp!",
  }),
);

reconnectButton.addEventListener("click", connect);

probeAll();
connect();
