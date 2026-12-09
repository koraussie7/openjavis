// wifi_setup.cpp — NVS-backed credentials + a serial setup wizard + a connect
// routine that targets the AP's actual channel.
//
// Why the channel targeting: on the 3903.A2 AP the ESP32's auth frames to the
// default channel were never answered (WIFI_REASON_AUTH_EXPIRE). Scanning
// first, then calling WiFi.begin(ssid, pass, channel, bssid) — or at least
// settling on the scanned channel — makes the join reliable.
#include "wifi_setup.h"
#include <Arduino.h>
#include <WiFi.h>
#include <Preferences.h>
#include "esp_wifi.h"
#include "config.h"

static Preferences s_prefs;

static bool loadRaw(char *ssid, size_t ssidCap, char *pass, size_t passCap)
{
  s_prefs.begin("lyra", true);
  String s = s_prefs.getString("ssid", "");
  String p = s_prefs.getString("pass", "");
  s_prefs.end();
  if (s.length() == 0)
    return false;
  if (ssid && ssidCap)
  {
    strncpy(ssid, s.c_str(), ssidCap - 1);
    ssid[ssidCap - 1] = 0;
  }
  if (pass && passCap)
  {
    strncpy(pass, p.c_str(), passCap - 1);
    pass[passCap - 1] = 0;
  }
  return true;
}

bool wifiCredsSaved() { return loadRaw(nullptr, 0, nullptr, 0); }

bool wifiLoadCreds(char *ssid, size_t ssidCap, char *pass, size_t passCap)
{
  return loadRaw(ssid, ssidCap, pass, passCap);
}

void wifiSaveCreds(const char *ssid, const char *pass)
{
  s_prefs.begin("lyra", false);
  s_prefs.putString("ssid", ssid);
  s_prefs.putString("pass", pass);
  s_prefs.end();
}

// Read one line from Serial with a mask for the password. Returns length read;
// 0 on timeout.
static size_t readLine(char *buf, size_t cap, bool mask, uint32_t timeoutMs)
{
  size_t n = 0;
  uint32_t start = millis();
  while (millis() - start < timeoutMs)
  {
    while (Serial.available())
    {
      int c = Serial.read();
      if (c == '\r')
        continue;
      if (c == '\n')
      {
        buf[n] = 0;
        Serial.println();
        return n;
      }
      if (c == 8 || c == 127) // backspace
      {
        if (n > 0)
        {
          n--;
          Serial.print("\b \b");
        }
        continue;
      }
      if (n + 1 < cap)
      {
        buf[n++] = (char)c;
        Serial.print(mask ? '*' : (char)c);
      }
    }
    delay(10);
  }
  buf[n] = 0;
  Serial.println();
  return n;
}

// List visible networks so the user can pick the exact SSID (avoids the
// "3903A2 vs 3903.A2" class of typo).
static void printScan()
{
  Serial.println("[wifi] scanning for networks (2s)...");
  int n = WiFi.scanNetworks();
  if (n <= 0)
  {
    Serial.println("  (none found — is the AP on 2.4 GHz?)");
    return;
  }
  for (int i = 0; i < n; i++)
    Serial.printf("  %2d) %-24s %4d dBm  ch%-2d %s\n", i + 1,
                  WiFi.SSID(i).c_str(), (int)WiFi.RSSI(i), (int)WiFi.channel(i),
                  WiFi.encryptionType(i) == WIFI_AUTH_OPEN ? "open" : "secured");
  WiFi.scanDelete();
}

bool wifiRunSetupWizard()
{
  Serial.println("\n=== WiFi setup ===");
  Serial.println("Type the SSID exactly (or the number from the scan below).");
  printScan();

  char ssid[64], pass[80];
  for (int tries = 0; tries < 3; tries++)
  {
    Serial.print("SSID: ");
    size_t n = readLine(ssid, sizeof(ssid), false, 120000);
    if (n == 0)
    {
      Serial.println("[wifi] no input, aborting");
      return false;
    }
    // If they typed a scan index, resolve it to the SSID string.
    bool allDigits = true;
    for (size_t i = 0; i < n; i++)
      if (!isdigit((unsigned char)ssid[i]))
      {
        allDigits = false;
        break;
      }
    if (allDigits)
    {
      int idx = atoi(ssid) - 1;
      int cnt = WiFi.scanComplete();
      if (cnt <= 0)
      {
        cnt = WiFi.scanNetworks();
      }
      if (idx >= 0 && idx < cnt)
      {
        strncpy(ssid, WiFi.SSID(idx).c_str(), sizeof(ssid) - 1);
        ssid[sizeof(ssid) - 1] = 0;
        WiFi.scanDelete();
        Serial.printf("  -> using '%s'\n", ssid);
      }
    }

    Serial.print("Password (blank = open): ");
    readLine(pass, sizeof(pass), true, 120000);

    Serial.printf("[wifi] trying '%s' ...\n", ssid);
    WiFi.persistent(false);
    WiFi.mode(WIFI_STA);
    WiFi.setSleep(false);
    WiFi.begin(ssid, pass);
    uint32_t start = millis();
    while (WiFi.status() != WL_CONNECTED && millis() - start < 20000)
    {
      delay(400);
      Serial.print('.');
    }
    Serial.println();
    if (WiFi.status() == WL_CONNECTED && WiFi.localIP() != IPAddress(0, 0, 0, 0))
    {
      wifiSaveCreds(ssid, pass);
      Serial.printf("[wifi] saved. IP=%s  (reboot will reuse these)\n",
                    WiFi.localIP().toString().c_str());
      WiFi.disconnect(true);
      delay(200);
      return true;
    }
    Serial.println("[wifi] failed — check the SSID/password and try again");
    WiFi.disconnect(true);
  }
  return false;
}

bool wifiConnectSaved(uint32_t timeoutMs)
{
  char ssid[64], pass[80];
  if (!loadRaw(ssid, sizeof(ssid), pass, sizeof(pass)))
  {
    Serial.println("[wifi] no saved credentials");
    return false;
  }

  WiFi.persistent(false);
  WiFi.mode(WIFI_STA);
  WiFi.setSleep(false);
  // Many APs (this one included) are WPA2/WPA3-mixed or enable PMF/802.11w and
  // then never answer the ESP32's auth frame (WIFI_REASON_AUTH_EXPIRE). Pin to
  // WPA2-PSK personal with PMF off — the S3's WiFi 4 radio reliably completes
  // that. (SAE/WPA3-only networks can't be joined this way.)
  {
    wifi_config_t wc = {};
    strncpy((char *)wc.sta.ssid, ssid, sizeof(wc.sta.ssid) - 1);
    strncpy((char *)wc.sta.password, pass, sizeof(wc.sta.password) - 1);
    wc.sta.threshold.authmode = WIFI_AUTH_WPA2_PSK;
    wc.sta.pmf_cfg.capable = false;
    wc.sta.pmf_cfg.required = false;
    esp_wifi_set_config(WIFI_IF_STA, &wc);
  }
  // Join on the AP's actual channel rather than the default.
  int n = WiFi.scanNetworks();
  int ch = 0;
  for (int i = 0; i < n; i++)
    if (WiFi.SSID(i) == String(ssid))
    {
      ch = WiFi.channel(i);
      break;
    }
  WiFi.scanDelete();

  // begin() re-applies ssid/pass; the config above sets auth/PMF options.
  if (ch)
  {
    const uint8_t *bssid = nullptr; // let the stack pick by SSID on that channel
    WiFi.begin(ssid, pass, ch, bssid);
  }
  else
  {
    WiFi.begin(ssid, pass);
  }

  Serial.printf("[wifi] connecting to '%s'%s", ssid, ch ? " (pinned ch)" : "");
  uint32_t start = millis();
  while (!(WiFi.status() == WL_CONNECTED && WiFi.localIP() != IPAddress(0, 0, 0, 0)))
  {
    delay(400);
    Serial.print('.');
    if (millis() - start > timeoutMs)
      break;
  }
  Serial.println();
  if (WiFi.status() == WL_CONNECTED && WiFi.localIP() != IPAddress(0, 0, 0, 0))
  {
    Serial.printf("[wifi] connected, IP=%s RSSI=%ld ch=%d\n",
                  WiFi.localIP().toString().c_str(), (long)WiFi.RSSI(), (int)WiFi.channel());
    return true;
  }
  Serial.printf("[wifi] gave up (status=%d)\n", (int)WiFi.status());
  return false;
}
