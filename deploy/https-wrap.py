#!/usr/bin/env python3
"""TLS wrapper: https://0.0.0.0:8443 -> http://127.0.0.1:8008 (ws-proxy).
Gives phones a secure context (Cache API + mic) without Cloudflare's 100MB cap."""
import ssl, socket, select, sys, threading
LISTEN=("0.0.0.0",8443); UP=("127.0.0.1",8008)
CERT="/Users/brianyeon/openjavis/deploy/lan-cert.pem"
KEY="/Users/brianyeon/openjavis/deploy/lan-key.pem"
ctx=ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER); ctx.load_cert_chain(CERT,KEY)
def pump(a,b):
    try:
        while True:
            r,_,_=select.select([a,b],[],[],180)
            if not r: return
            for s in r:
                d=s.recv(65536)
                if not d: return
                (b if s is a else a).sendall(d)
    except Exception: pass
    finally:
        for s in (a,b):
            try:s.close()
            except:pass
def handle(raw):
    try:
        c=ctx.wrap_socket(raw,server_side=True)
        up=socket.create_connection(UP,10)
        pump(c,up)
    except Exception as e:
        sys.stderr.write("ERR "+str(e)+"\n"); 
        try:raw.close()
        except:pass
srv=socket.socket(socket.AF_INET,socket.SOCK_STREAM)
srv.setsockopt(socket.SOL_SOCKET,socket.SO_REUSEADDR,1)
srv.bind(LISTEN); srv.listen(100)
sys.stderr.write("https-wrap on 0.0.0.0:8443\n"); sys.stderr.flush()
while True:
    raw,_=srv.accept(); threading.Thread(target=handle,args=(raw,),daemon=True).start()
