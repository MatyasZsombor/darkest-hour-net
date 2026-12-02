/* Shared declarations for dhnet.dll. */
#pragma once
#include <windows.h>
#include <dplay.h>

#define DHNET_VERSION "0.2.8"

void logf_(const char *fmt, ...);
void guid_str(const GUID *g, char *out);
void hexdump(const char *tag, const void *data, DWORD size);
const char *ansi_or_null(const char *s);
void log_session(const char *tag, const DPSESSIONDESC2 *sd);

int cfg_str(const char *key, const char *def, char *out, int n);
DWORD cfg_dword(const char *key, DWORD def);

/* net.c */
HRESULT net_get_class_object(REFCLSID rclsid, REFIID riid, void **out);
void net_shutdown(void);
