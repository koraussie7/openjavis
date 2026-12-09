// main.cpp — Lyra JEV voice client for ESP32-S3.
//
// Speaks the same /ws wire protocol as public/client.js:
//   -> {"type":"start","profile":"lyra"}
//   <- {"type":"ready"} {"type":"persona",...} {"type":"pace",...}
//   -> binary: 200 ms PCM16 frames (16 kHz mono, 6400 bytes)
//   -> {"type":"user","text":"(voice)","partial":false}   (optional, VAD-gated)
//   <- {"type":"line","text":"...","audio":"<base64 WAV>"}
//   <- {"type":"listen",...} {"type":"hangup"}
//
// Push the BOOT button to start/end the call. While a call is active the mic
// streams continuously; the server's own VAD turns speech into user turns.
#include <Arduino.h>
#include <WiFi.h>
#include <WebSocketsClient.h>
#include "config.h"
#include "audio.h"
#include "wav.h"
#include "json_util.h"
#include "wifi_setup.h"

static WebSocketsClient ws;

static bool g_inCall = false;
static bool g_wsConnected = false;
static uint32_t g_lastButtonMs = 0;

static const size_t FRAME_SAMPLES = (size_t)MIC_SAMPLE_RATE * MIC_FRAME_MS / 1000;
static const size_t FRAME_BYTES = FRAME_SAMPLES * sizeof(int16_t);
static int16_t *g_frame = nullptr;

// ---------------------------------------------------------------------------
// Networking — credentials live in NVS and are set over serial, not compiled in.
// ---------------------------------------------------------------------------
// Forward decls.
static void endCall();
static void startCall();

// Blocking connect using saved creds; falls back to the setup wizard when no
// creds exist or `forceSetup` is set.
static bool bringUpWifi(bool forceSetup)
{
  if (STATIC_IP[0])
  {
    IPAddress ip, gw, sn;
    ip.fromString(STATIC_IP);
    gw.fromString(STATIC_GATEWAY);
    sn.fromString(STATIC_SUBNET);
    WiFi.config(ip, gw, sn);
  }
  if (forceSetup || !wifiCredsSaved())
    wifiRunSetupWizard();
  return wifiConnectSaved(30000);
}

// Non-blocking check for a "setup" command typed at the serial prompt, so the
// user can (re)configure WiFi later without a reflash. Call from loop().
static void pollSerialSetup()
{
  static char line[16];
  static size_t n = 0;
  while (Serial.available())
  {
    int c = Serial.read();
    if (c == '\n' || c == '\r')
    {
      line[n] = 0;
      n = 0;
      if (strcasecmp(line, "setup") == 0)
      {
        endCall();
        Serial.println("[wifi] reconfiguring...");
        bringUpWifi(true);
        startCall();
      }
      else if (strcasecmp(line, "scan") == 0)
      {
        WiFi.scanNetworks();
        for (int i = 0; i < WiFi.scanComplete(); i++)
          Serial.printf("  %s  %ld dBm ch%d\n", WiFi.SSID(i).c_str(),
                        (long)WiFi.RSSI(i), (int)WiFi.channel(i));
        WiFi.scanDelete();
      }
      else if (line[0])
      {
        Serial.println("[cli] commands: setup | scan");
      }
      continue;
    }
    if (n + 1 < sizeof(line))
      line[n++] = (char)c;
  }
}

static void sendStart()
{
  char msg[96];
  snprintf(msg, sizeof(msg), "{\"type\":\"start\",\"profile\":\"%s\"}", PERSONA_ID);
  ws.sendTXT(msg);
  Serial.printf("[ws] -> %s\n", msg);
}

static void playLineAudio(const char *json, size_t len)
{
  size_t wavLen = 0;
  uint8_t *wavBytes = jsonGetBase64(json, len, "audio", &wavLen);
  if (!wavBytes)
    return;

  WavInfo info;
  if (wavParse(wavBytes, wavLen, &info))
  {
    size_t monoLen = 0;
    int16_t *mono = wavToMonoS16(info, &monoLen);
    if (mono)
    {
      Serial.printf("[audio] playing %.1fs @ %uHz %uch\n",
                    (double)monoLen / info.sampleRate, (unsigned)info.sampleRate,
                    (unsigned)info.channels);
      audioPlayPcm16((const uint8_t *)mono, monoLen * sizeof(int16_t), 1,
                     info.sampleRate);
      free(mono);
    }
  }
  else
  {
    Serial.println("[audio] WAV parse failed");
  }
  free(wavBytes);
}

static void handleTextFrame(const uint8_t *payload, size_t len)
{
  const char *json = (const char *)payload;
  char type[16] = {0};
  jsonGetString(json, len, "type", type, sizeof(type));

  if (!strcmp(type, "ready"))
  {
    Serial.println("[ws] <- ready");
  }
  else if (!strcmp(type, "persona"))
  {
    char name[64] = {0};
    jsonGetString(json, len, "name", name, sizeof(name));
    Serial.printf("[ws] <- persona: %s\n", name);
  }
  else if (!strcmp(type, "line"))
  {
    char text[512] = {0};
    jsonGetString(json, len, "text", text, sizeof(text));
    Serial.printf("[ws] <- line: %s\n", text);
    playLineAudio(json, len);
  }
  else if (!strcmp(type, "listen"))
  {
    playLineAudio(json, len);
  }
  else if (!strcmp(type, "hangup"))
  {
    Serial.println("[ws] <- hangup");
    endCall();
  }
  else if (!strcmp(type, "error"))
  {
    char what[64] = {0}, text[128] = {0};
    jsonGetString(json, len, "what", what, sizeof(what));
    jsonGetString(json, len, "text", text, sizeof(text));
    Serial.printf("[ws] <- error (%s): %s\n", what, text);
  }
  // "user", "pace", "decision", "stop" are informational; ignored.
}

static void onWsEvent(WStype_t type, uint8_t *payload, size_t len)
{
  switch (type)
  {
  case WStype_CONNECTED:
    g_wsConnected = true;
    Serial.println("[ws] connected");
    sendStart();
    break;
  case WStype_DISCONNECTED:
    g_wsConnected = false;
    g_inCall = false;
    Serial.println("[ws] disconnected");
    break;
  case WStype_TEXT:
    handleTextFrame(payload, len);
    break;
  case WStype_ERROR:
    Serial.println("[ws] error");
    break;
  default:
    break;
  }
}

static void startCall()
{
  if (g_inCall)
    return;
  g_inCall = true;
  Serial.println("[call] starting");
  ws.onEvent(onWsEvent);
  ws.setReconnectInterval(3000);
  if (SERVER_USE_TLS)
  {
    // Validates the server cert against the pinned CA in config.h (ISRG Root X1,
    // which Cloudflare/hosted TLS chains to). Replace TLS_ROOT_CA if yours differs.
    ws.beginSslWithCA(SERVER_HOST, SERVER_PORT, "/ws", TLS_ROOT_CA);
  }
  else
  {
    ws.begin(SERVER_HOST, SERVER_PORT, "/ws");
  }
}

static void endCall()
{
  if (!g_inCall)
    return;
  Serial.println("[call] ending");
  ws.disconnect();
  g_inCall = false;
}

// ---------------------------------------------------------------------------
// Mic streaming — one 200 ms frame per loop while in a call.
// ---------------------------------------------------------------------------
static void streamMicFrame()
{
  if (!g_inCall || !g_wsConnected)
    return;
  if (!audioReadMic(g_frame, FRAME_SAMPLES))
    return;

  // Energy gate: skip near-silent frames. Tune per mic gain.
  int64_t energy = 0;
  int32_t peak = 0;
  for (size_t i = 0; i < FRAME_SAMPLES; i++)
  {
    int v = abs((int)g_frame[i]);
    energy += v;
    if (v > peak)
      peak = v;
  }
  int32_t avg = (int32_t)(energy / (int64_t)FRAME_SAMPLES);
  static uint32_t lastLog = 0;
  if (millis() - lastLog > 2000)
  {
    lastLog = millis();
    Serial.printf("[mic] avg=%ld peak=%ld %s\n", (long)avg, (long)peak,
                  avg < MIC_GATE ? "(gated)" : "(send)");
  }
  if (avg < MIC_GATE)
    return; // ~silence; tune per mic gain

  ws.sendBIN((uint8_t *)g_frame, FRAME_BYTES);
}

// ---------------------------------------------------------------------------
// Button
// ---------------------------------------------------------------------------
static bool buttonPressed()
{
  int v = digitalRead(BUTTON_PIN);
  return BUTTON_ACTIVE_LOW ? (v == LOW) : (v == HIGH);
}

static void pollButton()
{
  static bool prev = false;
  bool now = buttonPressed();
  if (now && !prev && millis() - g_lastButtonMs > 400)
  {
    g_lastButtonMs = millis();
    if (g_inCall)
      endCall();
    else
      startCall();
  }
  prev = now;
}

// ---------------------------------------------------------------------------
void setup()
{
  Serial.begin(115200);
  delay(300);
  Serial.println("\n=== Lyra JEV · Waveshare client ===");
#if BOARD_WAVESHARE_1_85C
  Serial.printf("[board] Touch-LCD-1.85C rev %d (%s)\n", WS_1_85C_REVISION,
                WS_1_85C_REVISION >= 2 ? "ES8311/ES7210 I2C codecs"
                                       : "PCM5101 + MEMS mic, no I2C codec");
#elif BOARD_WAVESHARE_1_85 == 2
  Serial.println("[board] Touch-LCD-1.85 (PCM5101 + MEMS mic, no I2C codec)");
#else
  Serial.println("[board] generic ESP32-S3 devkit (INMP441 + MAX98357A)");
#endif

  pinMode(BUTTON_PIN, BUTTON_ACTIVE_LOW ? INPUT_PULLUP : INPUT_PULLDOWN);

  g_frame = (int16_t *)malloc(FRAME_BYTES);
  if (!g_frame)
  {
    Serial.println("[init] FATAL: frame buffer alloc failed (enable PSRAM)");
    while (true)
      delay(1000);
  }

  if (!audioInit())
  {
    Serial.println("[init] audio init failed — check I2S wiring");
    // Keep running so WiFi/WS still work for debugging.
  }

  bool online = bringUpWifi(false);

  // Auto-start a call on boot; press BOOT to hang up.
  if (online)
    startCall();
  else
    Serial.println("[wifi] not connected — type 'setup' to configure, then it retries");
}

void loop()
{
  ws.loop();
  pollButton();
  pollSerialSetup();
  streamMicFrame();
  delay(1);
}
