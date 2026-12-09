// wifi_setup.h — credentials stored on the board (NVS) and a serial setup wizard.
//
// The board configures itself: on first boot (or when you type "setup" at the
// serial prompt / hold BOOT on an unconfigured board) it asks for SSID and
// password over USB serial, saves them to NVS, and reconnects. Later boots
// reuse the saved values, so credentials never live in the firmware source.
#pragma once
#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

// True if an SSID is stored in NVS.
bool wifiCredsSaved();

// Prompts over Serial for SSID + password and stores them. Blocking; caller
// should only invoke when no connection is needed yet. Returns true on success.
bool wifiRunSetupWizard();

// Loads saved creds into the out buffers. Returns false if none saved.
bool wifiLoadCreds(char *ssid, size_t ssidCap, char *pass, size_t passCap);

// Saves creds to NVS.
void wifiSaveCreds(const char *ssid, const char *pass);

// Connects using saved creds: scans to find the AP's channel, then joins that
// channel directly (works around APs that stall on the default channel).
// Blocks until an IP is obtained or `timeoutMs` elapses. Returns true on success.
bool wifiConnectSaved(uint32_t timeoutMs);
