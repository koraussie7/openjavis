#!/usr/bin/env python3
"""Raw TCP reverse proxy: route by first request line.
   /live -> agent 8790 ; everything else -> web 3005. Handles WebSocket transparently."""
import os, plistlib, socket, select, sys, threading

LISTEN=("0.0.0.0",8008)
WEB=("127.0.0.1",3005)
AGENT=("127.0.0.1",8790)

# The agent's /live upgrade rejects (401) unless the request carries
# OPENLIVE_AGENT_SECRET (services/agent/src/live/ws.ts). The Next app normally
# attaches it, but here /live bypasses Next and comes straight to the agent, so
# the proxy injects it on WebSocket upgrades only. Source: env, else the
# agent's launchd plist (same place the agent itself is started from).
def load_secret():
    env=os.environ.get("OPENLIVE_AGENT_SECRET","").strip()
    if env: return env
    plist=os.path.expanduser("~/Library/LaunchAgents/com.user.openjavis.agent.plist")
    try:
        with open(plist,"rb") as f:
            ev=plistlib.load(f).get("EnvironmentVariables",{})
        return (ev.get("OPENLIVE_AGENT_SECRET") or "").strip()
    except Exception:
        return ""

AGENT_SECRET=load_secret()

def pump(a,b):
    try:
        while True:
            r,_,_=select.select([a,b],[],[],120)
            if not r: break
            for s in r:
                d=s.recv(65536)
                if not d: return
                (b if s is a else a).sendall(d)
    except Exception: pass
    finally:
        for s in (a,b):
            try:s.shutdown(socket.SHUT_RDWR)
            except:pass
            try:s.close()
            except:pass

def handle(c):
    try:
        head=b""
        while b"\r\n\r\n" not in head and len(head)<65536:
            d=c.recv(4096)
            if not d: c.close(); return
            head+=d
        # recv() reads past the header terminator, so split the body off first.
        # Otherwise the body bytes get re-emitted as header lines and the
        # upstream answers 400 Bad Request (every POST through this proxy broke).
        raw_head,_,body=head.partition(b"\r\n\r\n")
        line=raw_head.split(b"\r\n",1)[0].decode("latin1")
        path=line.split(" ")[1] if len(line.split(" "))>1 else "/"
        host,port=AGENT if path.split("?")[0].startswith("/live") else WEB
        # rewrite Host header to upstream
        parts=raw_head.split(b"\r\n")
        is_live=path.split("?")[0].startswith("/live")
        is_upgrade=any(p.lower().startswith(b"upgrade:") for p in parts[1:])
        header=[parts[0]]
        injected=not AGENT_SECRET
        for p in parts[1:]:
            if p==b"":  # blank line(s): the header terminator, keep out of the loop
                continue
            low=p.lower()
            if low.startswith(b"host:"):
                header.append(f"Host: {host}:{port}".encode())
            elif low.startswith(b"origin:") and is_live:
                header.append(b"Origin: http://localhost")
            elif low.startswith(b"x-openlive-secret:"):
                injected=True; header.append(p)
            else:
                header.append(p)
        # WebSocket upgrade to the agent needs the shared secret (agent-side check
        # in services/agent/src/live/ws.ts). /live here bypasses the Next proxy
        # that would attach it, so the proxy adds it — before the blank line.
        if is_live and is_upgrade and not injected:
            header.append(b"x-openlive-secret: "+AGENT_SECRET.encode())
            sys.stderr.write("inject x-openlive-secret -> /live upgrade\n"); sys.stderr.flush()
        head_out=b"\r\n".join(header)+b"\r\n\r\n"+body
        up=socket.create_connection((host,port),10)
        up.sendall(head_out)
        sys.stderr.write(f"{path} -> {host}:{port}\n"); sys.stderr.flush()
        pump(c,up)
    except Exception as e:
        sys.stderr.write("ERR "+str(e)+"\n"); 
        try:c.close()
        except:pass

srv=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
srv.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
srv.bind(LISTEN); srv.listen(100)
sys.stderr.write("ws-proxy listening on 0.0.0.0:8008\n"); sys.stderr.flush()
while True:
    c,_=srv.accept()
    threading.Thread(target=handle,args=(c,),daemon=True).start()
